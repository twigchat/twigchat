// Search and stream requests can return conflicting observations in either order.
// Give both endpoints the same sequence when their requests start.
let sequence = 0

export function nextDirectoryRequestOrder(): number {
  return ++sequence
}
