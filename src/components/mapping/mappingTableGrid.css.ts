/** Shared column tracks for mapping table rows (input … delete). */
const mappingTableColumns =
  "minmax(7.5rem, 10.5rem) minmax(0, 1fr) 3rem 4.5rem 4.5rem minmax(0, 1fr) 3.5rem";

export const mappingTableGap = "0.5rem";

/** Head labels start where the cell text does: row border + trigger pill / select inset. */
export const headTriggerInset = "calc(1px + 0.5rem)";
export const headSelectInset = "calc(2px + 0.55rem)";

/** Reorderable tables: a leading drag-handle column. */
export const reorderTableColumns = `1.1rem ${mappingTableColumns}`;
