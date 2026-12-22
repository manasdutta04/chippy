//! Finds laptops on the same network, with no internet needed.
//!
//! The mDNS service joins the network that is the default when it starts, and stays there. So
//! it has to be replaced after a Wi-Fi change, or it keeps listening on a network that is gone.

use std::sync::{Arc, Mutex, PoisonError};

use iroh::{
    EndpointId,
    address_lookup::{AddressLookup, EndpointData, Error, Item},
};
use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
use n0_future::{StreamExt, boxed::BoxStream};
use tokio::{sync::mpsc, task::AbortHandle};

#[derive(Clone, Debug)]
pub struct Lan(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    me: EndpointId,
    found: mpsc::Sender<EndpointId>,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    service: Option<MdnsAddressLookup>,
    listener: Option<AbortHandle>,
    /// What this laptop last announced, to repeat it on a new network.
    announced: Option<EndpointData>,
}

impl Lan {
    /// Reports laptops through `found` as they appear.
    pub fn new(me: EndpointId, found: mpsc::Sender<EndpointId>) -> Self {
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
            if let Some(data) = &state.announced {
                service.publish(data);
            }
            let found = self.0.found.clone();
            let listening = service.clone();
            let listener = tokio::spawn(async move {
                let mut events = listening.subscribe().await;
                drop(listening);
                while let Some(event) = events.next().await {
                    if let DiscoveryEvent::Discovered { endpoint_info, .. } = event {
                        // If the queue is full, the regular retries find it instead.
                        let _ = found.try_send(endpoint_info.endpoint_id);
                    }
                }
            });
            state.listener = Some(listener.abort_handle());
            state.service = Some(service);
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
}

impl AddressLookup for Lan {
    fn publish(&self, data: &EndpointData) {
        self.with(|state| {
            state.announced = Some(data.clone());
            if let Some(service) = &state.service {
                service.publish(data);
            }
        });
    }

    fn resolve(&self, id: EndpointId) -> Option<BoxStream<Result<Item, Error>>> {
        self.with(|state| state.service.as_ref()?.resolve(id))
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
    async fn laptop() -> (Endpoint, Lan, mpsc::Receiver<EndpointId>) {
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

    async fn sees(found: &mut mpsc::Receiver<EndpointId>, id: EndpointId) {
        let wait = async { while found.recv().await != Some(id) {} };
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
        sees(&mut a_found, b.id()).await;
        sees(&mut b_found, a.id()).await;
        connects(&a, &b).await;

        // As after a Wi-Fi change. A laptop that appears later must find it by its new start.
        lan.restart();
        let (c, _, mut c_found) = laptop().await;
        sees(&mut c_found, a.id()).await;
        connects(&c, &a).await;
    }
}
