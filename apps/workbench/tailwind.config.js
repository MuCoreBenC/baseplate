import animate from 'tailwindcss-animate'

/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      fontFamily: {
        sans: ['Poppins', 'ui-sans-serif', 'system-ui', 'sans-serif'],
        mono: ['JetBrains Mono', 'ui-monospace', 'SFMono-Regular', 'Menlo', 'monospace'],
      },
      colors: {
        ink: 'var(--bp-ink)',
        surface: 'var(--bp-surface)',
        surface2: 'var(--bp-surface-2)',
        line: 'var(--bp-line)',
        text: 'var(--bp-text)',
        muted: 'var(--bp-muted)',
        brand: 'var(--bp-blue)',
        cyan: 'var(--bp-cyan)',
        good: 'var(--bp-green)',
        warn: 'var(--bp-amber)',
        bad: 'var(--bp-red)',
        violet: 'var(--bp-violet)',
      },
      boxShadow: {
        panel: '0 1px 0 rgba(255,255,255,0.04) inset, 0 24px 48px -32px rgba(0,0,0,0.8)',
      },
      keyframes: {
        rise: {
          '0%': { opacity: '0', transform: 'translateY(6px)' },
          '100%': { opacity: '1', transform: 'translateY(0)' },
        },
        sweep: {
          '0%': { transform: 'translateX(-100%)' },
          '100%': { transform: 'translateX(100%)' },
        },
      },
      animation: {
        rise: 'rise 240ms cubic-bezier(0.22, 0.61, 0.36, 1) both',
        sweep: 'sweep 1.4s linear infinite',
      },
    },
  },
  plugins: [animate],
}
