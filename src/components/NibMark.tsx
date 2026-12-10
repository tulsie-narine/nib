import { useId } from "react";

/**
 * The Nib mark: a lowercase n in one rounded stroke, with a coral dot — the
 * mark Nib leaves on your text. `tile` draws it on the blue app-icon tile.
 */
export function NibMark({ size = 20, tile = false }: { size?: number; tile?: boolean }) {
  const id = useId();
  if (tile) {
    return (
      <svg width={size} height={size} viewBox="0 0 1024 1024" aria-hidden>
        <defs>
          <linearGradient id={`${id}g`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#4F6BFF" />
            <stop offset="1" stopColor="#2440E6" />
          </linearGradient>
        </defs>
        <rect width="1024" height="1024" rx="240" fill={`url(#${id}g)`} />
        <N stroke="#fff" />
        <circle cx="812" cy="744" r="68" fill="#FF6B5B" />
      </svg>
    );
  }
  return (
    <svg width={size} height={size} viewBox="200 240 700 580" aria-hidden>
      <N stroke="var(--brand)" />
      <circle cx="812" cy="744" r="68" fill="#FF6B5B" />
    </svg>
  );
}

function N({ stroke }: { stroke: string }) {
  return (
    <path
      d="M276 744 V 520 C 276 392 360 316 468 316 C 576 316 660 392 660 520 V 744"
      fill="none"
      stroke={stroke}
      strokeWidth="128"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  );
}
