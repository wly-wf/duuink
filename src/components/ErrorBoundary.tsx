import React from "react";
import { AlertTriangle } from "lucide-react";

type State = { error: Error | null };

export class ErrorBoundary extends React.Component<{ children: React.ReactNode }, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error("Unhandled UI error:", error, info.componentStack);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <main
        role="alert"
        className="flex min-h-screen flex-col items-center justify-center gap-3 bg-background p-6 text-center text-foreground"
      >
        <div className="rounded-xl border border-border bg-card p-6 shadow-[var(--shadow-card)] flex max-w-[380px] flex-col items-center gap-3">
          <span className="inline-grid size-10 place-items-center rounded-full bg-destructive/10 text-destructive" aria-hidden="true">
            <AlertTriangle className="size-5" strokeWidth={1.85} />
          </span>
          <h1 className="m-0 text-[15px] font-semibold text-foreground">界面出现异常</h1>
          <p className="m-0 break-words text-[13px] leading-relaxed text-muted-foreground">
            {this.state.error.message || "发生了未预期的渲染错误。"}
          </p>
          <button
            type="button"
            className="primary mt-1 inline-flex h-[34px] items-center justify-center rounded-lg bg-primary px-4 text-[13px] font-medium text-primary-foreground shadow-xs transition-colors hover:bg-primary-hover"
            onClick={() => window.location.reload()}
          >
            重新加载
          </button>
        </div>
      </main>
    );
  }
}
