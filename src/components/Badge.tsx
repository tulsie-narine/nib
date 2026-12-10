import { AnimatePresence, motion } from "motion/react";
import { useSnapshot } from "../lib/check";

/**
 * The button in the corner of the field being typed in: a coral count when
 * there are suggestions, the small blue Nib mark when the text is clean.
 * Clicks are caught natively (see badge_click.rs): this window never takes
 * focus, and WebView2 drops the first click on such a window.
 */
export function Badge() {
  const snap = useSnapshot();
  const count = snap?.issues.length ?? 0;

  return (
    <div className="h-screen w-screen grid place-items-center">
      <AnimatePresence mode="wait">
        {snap && (
          <motion.div
            key={count > 0 ? "marks" : "clean"}
            // Opacity only: scaling makes WebView2 stretch a bitmap of this
            // tiny element, which blurs it.
            initial={{ opacity: 0 }}
            // 70% at rest so it stays out of the way; solid on hover.
            animate={{ opacity: 0.7 }}
            whileHover={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.15 }}
            title={count > 0 ? `${count} suggestion${count === 1 ? "" : "s"}` : "No suggestions"}
            className="group h-6 w-6 grid place-items-center cursor-pointer"
          >
            {count > 0 ? (
              <span className="h-[18px] min-w-[18px] px-[4px] rounded-full bg-[var(--pen)] text-white text-[10.5px] font-bold leading-none grid place-items-center tabular-nums ring-[1.5px] ring-white shadow-[0_1px_3px_rgb(16_24_40/0.35)] transition-shadow duration-150 group-hover:shadow-[0_0_0_4px_color-mix(in_srgb,var(--pen)_28%,transparent)]">
                {count > 9 ? "9+" : count}
              </span>
            ) : (
              <span className="h-[16px] w-[16px] rounded-full bg-[var(--brand)] grid place-items-center ring-[1.5px] ring-white shadow-[0_1px_3px_rgb(16_24_40/0.3)]">
                <svg width="8" height="8" viewBox="220 260 500 520" aria-hidden>
                  <path
                    d="M276 744 V 520 C 276 392 360 316 468 316 C 576 316 660 392 660 520 V 744"
                    fill="none"
                    stroke="#fff"
                    strokeWidth="150"
                    strokeLinecap="round"
                  />
                </svg>
              </span>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
