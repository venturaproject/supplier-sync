import React from "react";
import { createRoot } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { BrowserRouter } from "react-router-dom";
import { Check, X } from "lucide-react";
import { Toaster } from "sonner";
import { App } from "./app";
import "./style.css";
import "./admin.css";
import "./budgets-admin-reference.css";
import "./supplier-reference.css";

const queryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 15_000, retry: 1 } },
});

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <QueryClientProvider client={queryClient}>
      <BrowserRouter><App /></BrowserRouter>
      <Toaster
        position="top-right"
        closeButton
        theme="light"
        icons={{
          success: <Check size={16} color="#059669" />,
          error: <X size={16} color="#dc2626" />,
        }}
        toastOptions={{
          className: "budgets-toast",
          style: {
            border: "1px solid #e2e8f0",
            background: "#fff",
            color: "#0f172a",
            boxShadow: "0 10px 30px #0f172a1a",
          },
        }}
      />
    </QueryClientProvider>
  </React.StrictMode>,
);
