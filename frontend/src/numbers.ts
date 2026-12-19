// Form helpers: v-model on a cleared number input yields '' (and +'' would be 0).
export const isBlank = (v: unknown) => v === null || v === undefined || String(v).trim() === ''
export const num = (v: unknown) => (isBlank(v) ? NaN : Number(v))
export const valid = (v: number) => Number.isFinite(v) && v >= 0
/** A number typed in a text field, French decimal comma accepted ("82,5"). */
export const dec = (v: unknown) => (isBlank(v) ? NaN : Number(String(v).trim().replace(',', '.')))
