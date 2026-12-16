export function BrandMark({ size = 26 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
      className="shrink-0"
    >
      {/* Machined industrial graphite housing */}
      <rect
        x="1"
        y="1"
        width="30"
        height="30"
        rx="7"
        fill="#111317"
        stroke="rgba(255,255,255,0.14)"
        strokeWidth="1.25"
      />
      {/* Bottom drive platter bar */}
      <rect x="6" y="21.5" width="20" height="3.5" rx="1.2" fill="#F3F4F6" />
      <circle cx="9.2" cy="23.25" r="0.9" fill="#FF5A1F" />
      {/* Signal Vermilion directional relocation vector */}
      <path
        d="M7 13H22.5M22.5 13L17.2 8M22.5 13L17.2 18"
        stroke="#FF5A1F"
        strokeWidth="2.6"
        strokeLinecap="square"
        strokeLinejoin="miter"
      />
      {/* Precision alignment rail */}
      <rect x="6" y="7.5" width="3" height="2.4" rx="0.6" fill="rgba(255,255,255,0.35)" />
    </svg>
  );
}
