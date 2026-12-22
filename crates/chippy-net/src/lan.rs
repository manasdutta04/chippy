//! Finds laptops on the same network, with no internet needed.
//!
//! The mDNS service joins the network that is the default when it starts, and stays there. So
//! it has to be replaced after a Wi-Fi change, or it keeps listening on a network that is gone.
//!
//! A laptop's name is only announced while it shows a pairing code, and only here. iroh could
//! announce it too, but that would also put it on the public address service.

use std::sync::{Arc, Mutex, PoisonError};

use iroh::{
    EndpointId,
    address_lookup::{AddressLookup, EndpointData, Error, Item, UserData},
};
use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
use n0_future::{StreamExt, boxed::BoxStream};
use tokio::{sync::mpsc, task::AbortHandle};

/// News about another laptop on this network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sighting {
    Seen {
        id: EndpointId,
        /// Present while that laptop shows a pairing code. Not to be trusted.
        name: Option<String>,
    },
    Gone(EndpointId),
}

#[derive(Clone, Debug)]
pub struct Lan(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    me: EndpointId,
    found: mpsc::Sender<Sighting>,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    service: Option<MdnsAddressLookup>,
    listener: Option<AbortHandle>,
    /// What this laptop last announced, to repeat it on a new network.
    announced: Option<EndpointData>,
    /// This laptop's name, while it may be announced.
    name: Option<String>,
}

impl Lan {
    /// Reports laptops through `found` as they appear.
    pub fn new(me: EndpointId, found: mpsc::Sender<Sighting>) -> Self {
        let lan = Lan(Arc::new(Inner {
            me,
            found,
            state: Mutex::default(),
        }));
        lan.restart();
        lan
    }

    /// Starts again on the current network.
    pub fn restart(&self) {
        self.with(|state| {
            state.stop();
            let service = match MdnsAddressLookup::builder()
                .service_name("chippy")
                .build(self.0.me)
            {
                Ok(service) => service,
                // Usually no network at all. The next address change tries again.
                Err(error) => {
                    tracing::info!(%error, "not looking for laptops on this network");
                    return;
                }
            };
            let found = self.0.found.clone();
            let listening = service.clone();
            let listener = tokio::spawn(async move {
                let mut events = listening.subscribe().await;
                drop(listening);
                while let Some(event) = events.next().await {
                    let sighting = match event {
                        DiscoveryEvent::Discovered { endpoint_info, .. } => {
                            seen(endpoint_info.endpoint_id, endpoint_info.data.user_data())
                        }
                        DiscoveryEvent::Expired { endpoint_id } => Sighting::Gone(endpoint_id),
                        _ => continue,
                    };
                    if found.send(sighting).await.is_err() {
                        return;
                    }
                }
            });
            state.listener = Some(listener.abort_handle());
            state.service = Some(service);
            state.publish();
        });
    }

    /// Starts or stops telling this network what this laptop is called.
    pub fn announce_name(&self, name: Option<&str>) {
        self.with(|state| {
            state.name = name.map(str::to_owned);
            state.publish();
        });
    }

    pub fn stop(&self) {
        self.with(State::stop);
    }

    fn with<T>(&self, act: impl FnOnce(&mut State) -> T) -> T {
        act(&mut self.0.state.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl State {
    fn stop(&mut self) {
        self.service = None;
        if let Some(listener) = self.listener.take() {
            listener.abort();
        }
    }

    fn publish(&self) {
        let (Some(service), Some(data)) = (&self.service, &self.announced) else {
            return;
        };
        // Leaving the name out would keep the last one, so no name is an empty one.
        let name = self.name.as_deref().unwrap_or_default();
        let mut data = data.clone();
        data.set_user_data(name.parse().ok());
        service.publish(&data);
    }
}

fn seen(id: EndpointId, name: Option<&UserData>) -> Sighting {
    let name = name.map(ToString::to_string);
    Sighting::Seen {
        id,
        name: name.filter(|name| !name.is_empty()),
    }
}

impl AddressLookup for Lan {
    fn publish(&self, data: &EndpointData) {
        self.with(|state| {
            state.announced = Some(data.clone());
            state.publish();
        });
    }

    fn resolve(&self, id: EndpointId) -> Option<BoxStream<Result<Item, Error>>> {
        let items = self.with(|state| state.service.as_ref()?.resolve(id))?;
        // While a laptop is being looked up, news about it only comes this way.
        let found = self.0.found.clone();
        let items = items.inspect(move |item| {
            if let Ok(item) = item {
                let _ = found.try_send(seen(id, item.user_data().as_ref()));
            }
        });
        Some(items.boxed())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iroh::{Endpoint, RelayMode, endpoint::presets};
    use tokio::time::timeout;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// Knows nothing but the local network: no relay, no address service.
    async fn laptop() -> (Endpoint, Lan, mpsc::Receiver<Sighting>) {
        let endpoint = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Disabled)
            .alpns(vec![b"test".to_vec()])
            .bind()
            .await
            .unwrap();
        let (sender, found) = mpsc::channel(32);
        let lan = Lan::new(endpoint.id(), sender);
        endpoint.address_lookup().unwrap().add(lan.clone());
        (endpoint, lan, found)
    }

    async fn sees(found: &mut mpsc::Receiver<Sighting>, id: EndpointId, name: Option<&str>) {
        let name = name.map(str::to_owned);
        let expected = Some(Sighting::Seen { id, name });
        let wait = async { while found.recv().await != expected {} };
        timeout(PATIENCE, wait).await.expect("never found");
    }

    async fn connects(from: &Endpoint, to: &Endpoint) {
        let (dialed, answered) = timeout(PATIENCE, async {
            tokio::join!(from.connect(to.id(), b"test"), async {
                to.accept().await.unwrap().await
            })
        })
        .await
        .expect("never connected");
        dialed.unwrap();
        answered.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a network that allows mDNS"]
    async fn laptops_find_each_other_without_internet() {
        let (a, lan, mut a_found) = laptop().await;
        let (b, _, mut b_found) = laptop().await;
        sees(&mut a_found, b.id(), None).await;
        sees(&mut b_found, a.id(), None).await;
        connects(&a, &b).await;

        // As after a Wi-Fi change. A laptop that appears later must find it by its new start.
        lan.restart();
        let (c, _, mut c_found) = laptop().await;
        sees(&mut c_found, a.id(), None).await;
        connects(&c, &a).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a network that allows mDNS"]
    async fn a_name_is_only_announced_while_asked() {
        let (a, lan, _) = laptop().await;
        let (_b, _, mut found) = laptop().await;
        sees(&mut found, a.id(), None).await;
        for name in ["Asha’s MacBook", "लैपटॉप & বাংলা"] {
            lan.announce_name(Some(name));
            sees(&mut found, a.id(), Some(name)).await;
            lan.announce_name(None);
            sees(&mut found, a.id(), None).await;
        }
        // Still announced after a Wi-Fi change.
        lan.announce_name(Some("Renamed"));
        lan.restart();
        sees(&mut found, a.id(), Some("Renamed")).await;
    }
}
