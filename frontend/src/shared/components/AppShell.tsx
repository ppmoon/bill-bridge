import type { ReactNode } from "react";

type AppShellProps = {
  children: ReactNode;
};

export function AppShell({ children }: AppShellProps) {
  return (
    <div className="bb-shell">
      <header className="bb-header">
        <h1>BillBridge</h1>
        <p>本地优先 · 默认零落盘 · 整数分对账</p>
      </header>
      <main className="bb-main">{children}</main>
    </div>
  );
}
