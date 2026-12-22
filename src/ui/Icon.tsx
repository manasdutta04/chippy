/** One icon set: 16 px grid, 1.5 px strokes, round joins. */
const paths = {
  menu: 'M2.75 5.5h10.5M2.75 10.5h10.5',
  back: 'M9.75 3.5 5.25 8l4.5 4.5',
  pause: 'M5.5 3.75v8.5M10.5 3.75v8.5',
  alert: 'M8 2.75 14 13.25H2L8 2.75ZM8 6.75v3M8 11.4v.1',
  close: 'm4 4 8 8M12 4l-8 8',
  check: 'm3.25 8.5 3 3 6.5-7',
  forward: 'M6.25 3.5 10.75 8l-4.5 4.5',
  /* A chip: the row from the panel, drawn small. */
  mark: 'M4.25 3.75h7.5a2.5 2.5 0 0 1 2.5 2.5v3.5a2.5 2.5 0 0 1-2.5 2.5h-7.5a2.5 2.5 0 0 1-2.5-2.5v-3.5a2.5 2.5 0 0 1 2.5-2.5ZM5 6.75v2.5',
} as const;

export type IconName = keyof typeof paths;

export function Icon({ name }: { name: IconName }) {
  return (
    <svg className="icon" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path d={paths[name]} />
    </svg>
  );
}
