// Drawn by hand, and the same as on the storyteller's tablet (its marks.rs).

/** A raised hand: a vote. */
export function Hand({ className }: { className: string }) {
  return (
    <svg viewBox="-4 -6 108 156" className={className} aria-hidden>
      <path
        fill="currentColor"
        d="M37 150C39 139 38 131 33 125C21 118 9 105 -2 82C8 90 17 96 25 101C28 102 30 99 29 94C27 81 21 68 15 54C11 44 6 34 -3 21C10 29 19 41 25 54C30 66 34 75 39 80C42 77 38 65 35 50C32 34 31 18 23 -2C37 11 43 30 44 48C45 61 47 74 50 78C53 74 53 61 55 46C57 29 61 14 60 -5C71 14 69 33 65 49C62 62 60 75 62 80C67 76 71 64 76 53C82 41 90 32 101 24C97 37 90 48 85 58C79 71 76 84 76 97C75 111 69 121 67 131C66 138 67 144 69 150Z"
      />
      <path
        fill="none"
        stroke="#000"
        strokeWidth="2.6"
        d="M17 60L26 54M34 47L44 45M55 43L66 45M75 55L85 58M8 97L15 90M40 92C41 101 42 108 44 116M51 90C51 99 52 107 52 115M62 92C62 101 61 108 60 116M44 128L48 144M58 128L57 142"
      />
    </svg>
  );
}

/** The scratch through a dead player's name. */
export function Strike() {
  return (
    <svg viewBox="0 0 100 16" preserveAspectRatio="none" className="strike" aria-hidden>
      <path d="M0 9.5L22 6.8L47 8.2L74 5.2L100 6.4L73 7.6L48 10.8L21 9.2ZM9 12.5L55 11.4L88 8.8L56 12.9Z" />
    </svg>
  );
}

/** The circle round whoever is up for execution. */
export function Ring() {
  return (
    <svg viewBox="-4 -4 168 68" preserveAspectRatio="none" className="circled" aria-hidden>
      <path
        vectorEffect="non-scaling-stroke"
        d="M128 9C96 1 38 2 15 16C-6 31 14 50 58 55C104 60 152 50 156 31C159 14 120 4 70 5M30 8C8 16 0 34 20 45C46 59 112 58 142 44"
      />
    </svg>
  );
}
