# Frontend

## Stack and entrypoints

Supplier Sync is a TypeScript React SPA built with Vite. Dependencies are
managed with pnpm and locked in `frontend/pnpm-lock.yaml`. Tailwind utilities
and Radix-based shadcn components provide the UI; TanStack Query owns remote
state, TanStack Table owns data tables, React Router handles navigation, and
Recharts renders dashboard charts.

```text
frontend/src/
├── app.tsx                    application shell, route dispatch, supplier pages
├── admin.tsx                  administration pages and account/access workflows
├── dashboard-widgets.tsx      synchronization dashboard widgets
├── api-clients.tsx            API-client management
├── domain/models.ts           shared domain/API data contracts
├── features/                  focused auth and administration UI
├── services/                  API adapters grouped by domain
├── components/ui/             shared Radix/shadcn primitives
├── components/                shared app controls
├── lib/                       shared HTTP and utility functions
├── i18n.ts                    English and Spanish UI messages
└── data-table.tsx             shared TanStack Table rendering and pagination
```

`app.tsx` and `admin.tsx` still contain large page workflows and should be
split incrementally into focused feature components. Authentication UI and the
global administration search have been extracted; keep moving page-specific
state and presentation into their feature folders rather than growing these
entrypoints further.

## State and API boundary

Use TanStack Query for server state and invalidate the affected query keys after
mutations. JSON requests go through domain adapters in `src/services/`, using
`src/lib/http.ts` (`requestJson`) so credentials, JSON headers, empty responses,
and error handling stay consistent.
Binary avatar upload/download uses `fetch` because it does not follow the JSON
request contract.

The backend remains authoritative for authentication, permissions, and input
validation. Hiding a button or redirecting a route is not an authorization
boundary. Keep API error codes separate from user-facing copy and translate
messages at the UI boundary.

Keep endpoint paths and payload construction in the domain adapters; UI
components should call named operations rather than constructing URLs.

## Localization and UI

All user-facing interface text belongs in `src/i18n.ts` and should be rendered
through `t("namespace.message")`. English and Spanish catalogs are checked by
TypeScript for missing and extra keys. Fixed provider names, product data,
permission identifiers, and the Supplier Sync brand are data/brand values, not
translatable UI copy.

Prefer the shared components in `components/ui/` and Tailwind utilities. Avoid
adding new global or page-specific CSS; the existing reference CSS files are
legacy styling and should be reduced as screens are migrated to shared
components.

Treat these conventions as app-wide: catalog/source cards, dashboards,
administration forms, API-client dialogs, settings, and future screens should
share the same component and typography system rather than defining local
variants.

### shadcn-style forms and dialogs

- Keep a compact, consistent type scale: dialog titles `text-lg` (18 px),
  labels/body/control text `text-sm` (14 px), and helper text `text-xs` (12 px).
  Do not rely on browser heading defaults; set the title size explicitly.
- Align labels directly above their controls with a small consistent gap
  (`gap-1.5`/`gap-2`). Use shared `Label`, `Input`, `Select`, and `Button`
  primitives; keep controls around `h-9` and button text at a readable 13–14 px.
- Use restrained spacing and padding (`gap-3`/`gap-4`, `p-3`/`p-4`) for grouped
  settings. Keep helper copy visually secondary without shrinking labels or
  buttons.
- Use the shared `Button` component without the legacy `bo-button` CSS classes.
  Those classes set a 10 px custom font and can override the shared button
  scale. Do not mix both button systems on one control.
- Keep dialog actions in a neutral `<div>` container, not a semantic `<footer>`.
  The legacy global `footer` rule adds a large top margin/border and applies a
  tiny monospace font; using it inside a dialog makes the separator and button
  typography visibly inconsistent.
- Avoid mixing custom inline font styles with the shared component scale.
  Check both light/dark themes and narrow viewports; constrain tall dialogs and
  make their content scroll instead of pushing actions off-screen.

### shadcn-style cards

- Build cards from the shared `Card` primitive or equivalent Tailwind utilities:
  neutral surface, subtle border/shadow, rounded corners, and consistent
  `p-4`/`gap-3` spacing. Avoid tiny bespoke typography and dense legacy CSS.
- Give each card a clear hierarchy: compact icon/status row, a `text-base`
  semibold title, secondary identifiers/helper text at `text-xs`, and metadata
  labels at `text-xs` with values at `text-sm`.
- Use `Badge` for status and shared `Button` variants for actions. Keep action
  labels readable (13–14 px), controls aligned, and wrapping safe on narrow
  cards.
- Use the shared `CardTitle` default (18 px) or set an explicit size; do not let
  browser heading defaults create a different scale in admin or settings cards.
- Support light and dark themes with matching neutral surfaces and borders.
  Remove obsolete page-specific card rules when migrating markup to utilities
  so legacy selectors do not override the shared design.

## Commands

```bash
cd frontend
pnpm lint
pnpm build
```
