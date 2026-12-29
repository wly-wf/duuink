import React from "react";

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
        style={{
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          justifyContent: "center",
          gap: "12px",
          minHeight: "100vh",
          padding: "24px",
          textAlign: "center",
        }}
      >
        <h1 style={{ fontSize: "16px", margin: 0 }}>界面出现异常</h1>
        <p style={{ fontSize: "13px", opacity: 0.75, margin: 0, maxWidth: "360px", wordBreak: "break-word" }}>
          {this.state.error.message || "发生了未预期的渲染错误。"}
        </p>
        <button
          type="button"
          className="primary"
          onClick={() => window.location.reload()}
        >
          重新加载
        </button>
      </main>
    );
  }
}
