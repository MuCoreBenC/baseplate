import animate from 'tailwindcss-animate'

/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      fontFamily: {
        sans: ['Poppins', 'ui-sans-serif', 'system-ui', 'sans-serif'],
        mono: ['ui-monospace', 'SFMono-Regular', 'Menlo', 'monospace'],
      },
      colors: {
        ink: 'var(--bp-ink)',
        paper: 'var(--bp-paper)',
        card: 'var(--bp-card)',
        line: 'var(--bp-line-2)',
        body: 'var(--bp-ink-2)',
        muted: 'var(--bp-muted-2)',
        brand: 'var(--bp-blue)',
        cyan: 'var(--bp-cyan)',
        good: 'var(--bp-green)',
        warn: 'var(--bp-amber)',
        bad: 'var(--bp-red)',
        violet: 'var(--bp-violet)',
      },
      boxShadow: {
        card: '0 1px 2px rgba(16, 24, 40, 0.04), 0 12px 32px -16px rgba(16, 24, 40, 0.18)',
        lift: '0 2px 4px rgba(16, 24, 40, 0.05), 0 24px 48px -24px rgba(16, 24, 40, 0.28)',
      },
      borderRadius: {
        xl2: '18px',
      },
      keyframes: {
        rise: {
          '0%': { opacity: '0', transform: 'translateY(6px)' },
          '100%': { opacity: '1', transform: 'translateY(0)' },
        },
        shimmer: {
          '0%': { backgroundPosition: '-200% 0' },
          '100%': { backgroundPosition: '200% 0' },
        },
      },
      animation: {
        rise: 'rise 260ms cubic-bezier(0.22, 0.61, 0.36, 1) both',
        shimmer: 'shimmer 1.6s linear infinite',
      },
    },
  },
  plugins: [animate],
}
