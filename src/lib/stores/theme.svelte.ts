/** Colour themes. Each non-default key has matching `data-design` blocks in app.css. */
export const designs = {
  default: 'Default',
  selbu: 'Selbu',
  german: 'German',
  classic: 'Classic',
} as const;

export type Design = keyof typeof designs;

export const isDesign = (v: string | null): v is Design => v != null && Object.hasOwn(designs, v);

export const themeStore = $state<{ value: 'dark' | 'light'; design: Design; snow: boolean }>({
  value: 'dark',
  design: 'default',
  /** Snowfall overlay, projector only. */
  snow: false,
});
