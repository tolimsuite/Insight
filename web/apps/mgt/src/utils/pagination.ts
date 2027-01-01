export function hasMorePageTotal(
  page: number,
  size: number,
  itemCount: number,
  hasMore: boolean
): number {
  const safePage = Number.isFinite(page) && page > 0 ? Math.floor(page) : 1;
  const safeSize = Number.isFinite(size) && size > 0 ? Math.floor(size) : 20;
  const safeCount = Number.isFinite(itemCount) && itemCount > 0 ? Math.floor(itemCount) : 0;
  if (hasMore) {
    return safePage * safeSize + 1;
  }
  return Math.max(0, (safePage - 1) * safeSize + safeCount);
}
