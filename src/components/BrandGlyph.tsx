// Single source of truth for the Duuink "文A" brand vector glyph.
// Kept dependency-free so lightweight windows (such as selection-float) can
// import it without pulling icon libraries or Radix UI into their chunk.

export const BRAND_GLYPH_PATHS = [
  "M22.5 12.0 V17.2",
  "M10.2 18.0 H34.8",
  "M29.8 18.0 C27.8 27.2 21.8 34.4 11.4 39.2",
  "M16.2 23.6 C19.8 29.8 25.2 34.8 32.2 38.0",
  "M34.8 52.2 L43.8 29.4 L52.8 52.2",
  "M38.0 45.0 H49.6",
] as const;

export function BrandGlyph({
  className,
  groupClassName,
  stroke,
  strokeWidth = 5.1,
  ariaLabel,
}: {
  className?: string;
  groupClassName?: string;
  stroke?: string;
  strokeWidth?: number;
  ariaLabel?: string;
}) {
  return (
    <svg
      className={className}
      viewBox="0 0 64 64"
      fill="none"
      shapeRendering="geometricPrecision"
      role={ariaLabel ? "img" : undefined}
      aria-label={ariaLabel}
      aria-hidden={ariaLabel ? undefined : true}
    >
      <g
        className={groupClassName}
        stroke={stroke}
        strokeWidth={strokeWidth}
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {BRAND_GLYPH_PATHS.map((d) => (
          <path key={d} d={d} />
        ))}
      </g>
    </svg>
  );
}

export function BrandMark({
  className = "app-icon size-[18px] shrink-0",
  ariaLabel,
}: {
  className?: string;
  ariaLabel?: string;
}) {
  return <BrandGlyph className={className} stroke="currentColor" strokeWidth={5.1} ariaLabel={ariaLabel} />;
}
