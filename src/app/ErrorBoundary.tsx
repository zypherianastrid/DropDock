import { Component, type ErrorInfo, type ReactNode } from "react";
import { type WithTranslation, withTranslation } from "react-i18next";
import { Button, DropDockMark, EmptyState } from "../ui";

interface ErrorBoundaryProps extends WithTranslation {
  children: ReactNode;
  onReset?: () => void;
}

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
}

class ErrorBoundaryInner extends Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = {
    hasError: false,
    errorMessage: "",
  };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      errorMessage: error.message,
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("DropDock UI ErrorBoundary caught error:", error, info);
  }

  private handleReload = () => {
    this.setState({ hasError: false, errorMessage: "" });
    this.props.onReset?.();
  };

  render() {
    if (this.state.hasError) {
      const { t } = this.props;
      return (
        <div className="h-full w-full flex items-center justify-center p-gutter-xl bg-dd-surface">
          <EmptyState
            icon={<DropDockMark className="w-10 h-10" />}
            title={t("errors.boundaryTitle")}
            description={this.state.errorMessage || t("errors.boundaryDesc")}
            action={
              <Button variant="primary" onPress={this.handleReload}>
                {t("errors.reloadView")}
              </Button>
            }
          />
        </div>
      );
    }

    return this.props.children;
  }
}

export const ErrorBoundary = withTranslation()(ErrorBoundaryInner);
