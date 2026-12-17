import React from "react";
import { AlertTriangle, RotateCcw } from "lucide-react";

interface Props {
  sectionName: string;
  onBack?: () => void;
  children: React.ReactNode;
}

interface State {
  error: Error | null;
}

/**
 * Isolated per-tool ErrorBoundary (Frontend Spec Rule #1):
 * Guarantees that an unexpected runtime error inside any pushed tool page NEVER crashes
 * the sidebar or leaves the user stuck on a blank screen.
 */
export class SectionErrorBoundary extends React.Component<Props, State> {
  constructor(props: Props) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidUpdate(prevProps: Props) {
    if (prevProps.sectionName !== this.props.sectionName && this.state.error) {
      this.setState({ error: null });
    }
  }

  render() {
    if (this.state.error) {
      return (
        <div className="surface-card rounded-2xl p-6 text-center space-y-4">
          <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-full bg-[var(--danger-soft)] text-[var(--danger)]">
            <AlertTriangle className="h-6 w-6" />
          </div>
          <div className="space-y-1">
            <h3 className="text-[16px] font-semibold text-[var(--text-primary)]">
              Đã phát sinh lỗi tạm thời tại mục này
            </h3>
            <p className="mx-auto max-w-md text-[13px] text-[var(--text-secondary)]">
              {this.state.error.message || "Lỗi hiển thị dữ liệu giao diện."}
            </p>
          </div>
          <div className="flex items-center justify-center gap-2.5">
            <button
              type="button"
              onClick={() => this.setState({ error: null })}
              className="btn-ios-primary inline-flex items-center gap-1.5 px-4 py-2 text-[13px]"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              <span>Thử tải lại</span>
            </button>
            {this.props.onBack && (
              <button
                type="button"
                onClick={this.props.onBack}
                className="btn-ios-secondary px-4 py-2 text-[13px]"
              >
                Quay lại Công cụ
              </button>
            )}
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}
