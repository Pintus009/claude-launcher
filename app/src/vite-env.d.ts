/// <reference types="vite/client" />

// L'attributo popover manca nei tipi di React 18.
declare namespace React {
  interface HTMLAttributes<T> { popover?: 'auto' | 'manual' }
}
