import type { SupplierProvider } from "../../domain/models";

export const SOURCE_PROVIDER_OPTIONS = [
  { value: "dummyjson", label: "DummyJSON", abbreviation: "DJ" },
  { value: "fakestore", label: "FakeStore", abbreviation: "FS" },
] as const satisfies readonly {
  value: SupplierProvider;
  label: string;
  abbreviation: string;
}[];

export function isSupplierProvider(value: string): value is SupplierProvider {
  return SOURCE_PROVIDER_OPTIONS.some((provider) => provider.value === value);
}
