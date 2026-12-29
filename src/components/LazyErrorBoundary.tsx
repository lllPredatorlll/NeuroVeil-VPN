import React from "react";

interface LazyErrorBoundaryProps {
  children: React.ReactNode;
  resetKey?: string | number | null;
  onError?: () => void;
}

interface LazyErrorBoundaryState {
  hasError: boolean;
}

export class LazyErrorBoundary extends React.Component<
  LazyErrorBoundaryProps,
  LazyErrorBoundaryState
> {
  constructor(props: LazyErrorBoundaryProps) {
    super(props);
    this.state = { hasError: false };
  }

  static getDerivedStateFromError(): LazyErrorBoundaryState {
    return { hasError: true };
  }

  componentDidCatch() {
    this.props.onError?.();
  }

  componentDidUpdate(prevProps: LazyErrorBoundaryProps) {
    if (this.state.hasError && prevProps.resetKey !== this.props.resetKey) {
      this.setState({ hasError: false });
    }
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="flex-1 flex flex-col items-center justify-center p-6 text-center gap-2 text-xs text-slate-400">
          <span>Не удалось загрузить экран.</span>
          <button
            type="button"
            onClick={() => this.setState({ hasError: false })}
            className="px-3 py-1.5 rounded-lg nv-tonal-btn text-cyan-300 font-semibold cursor-pointer"
          >
            Повторить
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}
