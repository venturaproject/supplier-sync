import { flexRender, type Table as TanStackTable } from "@tanstack/react-table";
import { ArrowDown, ArrowUp, ChevronLeft, ChevronRight, ChevronsLeft, ChevronsRight, GripVertical } from "lucide-react";
import { t } from "./i18n";
import { Button } from "./components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./components/ui/select";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "./components/ui/table";

export function DataTable<T>({ table, emptyMessage, tableClassName }: {
  table: TanStackTable<T>;
  emptyMessage: string;
  tableClassName?: string;
}) {
  const pageCount = Math.max(1, table.getPageCount());
  const currentPage = table.getState().pagination.pageIndex + 1;
  const total = table.getRowCount();

  const start = total === 0 ? 0 : (table.getState().pagination.pageIndex * table.getState().pagination.pageSize) + 1;
  const end = Math.min(start + table.getRowModel().rows.length - 1, total);

  return <div className="grid gap-0">
    <Table className={tableClassName}>
      <TableHeader>
        {table.getHeaderGroups().map((group) => <TableRow key={group.id}>
          {group.headers.map((header) => <TableHead key={header.id} className="!h-10 !border-b !border-zinc-200 !bg-white !px-2 !text-left !align-middle !font-[Manrope,system-ui,sans-serif] !text-sm !font-medium !normal-case !tracking-normal !text-zinc-500 dark:!border-zinc-700 dark:!bg-zinc-900 dark:!text-zinc-400" style={{ fontFamily: "Manrope, system-ui, sans-serif", letterSpacing: "normal" }} aria-sort={
            header.column.getIsSorted() === "asc" ? "ascending" :
              header.column.getIsSorted() === "desc" ? "descending" : "none"
          }>
            {header.isPlaceholder ? null : <div className="flex items-center gap-1">
              {!["select", "actions"].includes(header.column.id) && <GripVertical className="size-3.5 shrink-0 text-zinc-400/60" />}
              {header.column.getCanSort() ? (
                <Button type="button" variant="ghost" size="sm" className="h-8 px-1 !font-[Manrope,system-ui,sans-serif] !text-sm !font-medium !normal-case !tracking-normal !text-zinc-600 hover:bg-zinc-100 dark:!text-zinc-300 dark:hover:bg-zinc-800" style={{ fontFamily: "Manrope, system-ui, sans-serif", letterSpacing: "normal" }} onClick={() => header.column.toggleSorting()}>
                  {flexRender(header.column.columnDef.header, header.getContext())}
                  {header.column.getIsSorted() === "asc" ? <ArrowUp className="size-4" /> : header.column.getIsSorted() === "desc" ? <ArrowDown className="size-4" /> : null}
                </Button>
              ) : flexRender(header.column.columnDef.header, header.getContext())}
            </div>}
          </TableHead>)}
        </TableRow>)}
      </TableHeader>
      <TableBody>
        {table.getRowModel().rows.length === 0
          ? <TableRow><TableCell colSpan={table.getVisibleLeafColumns().length} className="!h-24 !text-center !text-sm !text-zinc-500 dark:!text-zinc-400">{emptyMessage}</TableCell></TableRow>
          : table.getRowModel().rows.map((row) => <TableRow key={row.id}>
            {row.getVisibleCells().map((cell) => <TableCell
              key={cell.id}
              className={tableClassName === "bo-users-table"
                ? undefined
                : "!h-auto !border-t-0 !border-b !border-zinc-100 !px-4 !py-3 !text-[13px] !text-zinc-600 [&_strong]:!text-[13px] [&_strong]:!font-semibold [&_strong]:!text-zinc-900 [&_small]:!text-[11px] [&_small]:!text-zinc-500 [&_code]:!text-xs [&_code]:!text-zinc-500 dark:!border-zinc-800 dark:!text-zinc-300 dark:[&_strong]:!text-zinc-100 dark:[&_small]:!text-zinc-400 dark:[&_code]:!text-zinc-400"}
            >{flexRender(cell.column.columnDef.cell, cell.getContext())}</TableCell>)}
          </TableRow>)}
      </TableBody>
    </Table>
    <div className="flex min-h-14 flex-col items-center justify-between gap-3 border-t border-zinc-200 px-4 py-2 text-sm text-zinc-500 sm:flex-row dark:border-zinc-700 dark:text-zinc-400">
      <span className="whitespace-nowrap">{t("table.showingRange", { start: String(start), end: String(end), total: String(total) })}</span>
      <div className="flex flex-wrap items-center justify-end gap-4">
        <div className="flex items-center gap-2">
          <span className="whitespace-nowrap">{t("table.rowsPerPage")}</span>
          <Select value={String(table.getState().pagination.pageSize)} onValueChange={(value) => table.setPageSize(Number(value))}>
            <SelectTrigger className="h-8 w-[70px]" aria-label={t("table.rowsPerPage")}><SelectValue /></SelectTrigger>
            <SelectContent>{[10, 20, 50, 100].map((size) => <SelectItem key={size} value={String(size)}>{size}</SelectItem>)}</SelectContent>
          </Select>
        </div>
        <span className="whitespace-nowrap">{t("table.pageOf", { current: String(currentPage), total: String(pageCount) })}</span>
        <div className="flex items-center gap-1">
          <Button type="button" variant="outline" size="icon" className="size-8" aria-label={t("table.firstPage")} onClick={() => table.setPageIndex(0)} disabled={!table.getCanPreviousPage()}><ChevronsLeft /></Button>
          <Button type="button" variant="outline" size="icon" className="size-8" aria-label={t("table.previousPage")} onClick={() => table.previousPage()} disabled={!table.getCanPreviousPage()}><ChevronLeft /></Button>
          <Button type="button" variant="outline" size="icon" className="size-8" aria-label={t("table.nextPage")} onClick={() => table.nextPage()} disabled={!table.getCanNextPage()}><ChevronRight /></Button>
          <Button type="button" variant="outline" size="icon" className="size-8" aria-label={t("table.lastPage")} onClick={() => table.setPageIndex(pageCount - 1)} disabled={!table.getCanNextPage()}><ChevronsRight /></Button>
        </div>
      </div>
    </div>
  </div>;
}
