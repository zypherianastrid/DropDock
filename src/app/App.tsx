import { domMax, LazyMotion, MotionConfig } from "motion/react";
import { lazy, Suspense, useEffect, useState } from "react";
import { I18nextProvider, useTranslation } from "react-i18next";
import {
  type BaseLocationHook,
  Route,
  Router,
  Switch,
  useLocation,
} from "wouter";
import { useHashLocation } from "wouter/use-hash-location";
import { DownloadsPage } from "../features/downloads/DownloadsPage";
import { MiniWindowPage } from "../features/mini/MiniWindowPage";

const CategoryPage = lazy(async () => ({
  default: (await import("../features/downloads/CategoryPage")).CategoryPage,
}));
const DetailFilesPage = lazy(async () => ({
  default: (await import("../features/downloads/DetailFilesPage")).DetailFilesPage,
}));
const DownloadDetailPage = lazy(async () => ({
  default: (await import("../features/downloads/DownloadDetailPage")).DownloadDetailPage,
}));
const GrabberPage = lazy(async () => ({
  default: (await import("../features/grabber/GrabberPage")).GrabberPage,
}));
const SettingsPage = lazy(async () => ({
  default: (await import("../features/settings/SettingsPage")).SettingsPage,
}));
import { isTauriRuntime } from "../lib/ipc";
import {
  APP_VERSION,
  type AppMetadata,
  fetchAppMetadata,
  showMainWindow,
} from "../lib/tauri";
import { useInitializeAppData } from "../lib/useAppData";
import { addToast, Button, DropDockMark, EmptyState, ToastRegion } from "../ui";
import { ErrorBoundary } from "./ErrorBoundary";
import { i18n } from "./i18n";
import { ShellLayout } from "./ShellLayout";
import { useTheme } from "./theme";

const DevGalleryPage = import.meta.env.DEV
  ? lazy(async () => {
      const mod = await import("../features/gallery/GalleryPage");
      return { default: mod.GalleryPage };
    })
  : null;

function NotFoundView() {
  const { t } = useTranslation();
  const [, navigate] = useLocation();
  return (
    <div className="flex-1 flex items-center justify-center">
      <EmptyState
        icon={<DropDockMark className="w-10 h-10" />}
        title={t("errors.notFoundTitle")}
        description={t("errors.notFoundDesc")}
        action={
          <Button variant="secondary" onPress={() => navigate("/active")}>
            {t("errors.goActive")}
          </Button>
        }
      />
    </div>
  );
}

function AppRoutes({ metadata }: { metadata: AppMetadata }) {
  const { t } = useTranslation();
  const [, navigate] = useLocation();

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unlistenSettings: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;
    let unlistenOpenDownload: (() => void) | undefined;

    void import("@tauri-apps/api/event").then(async ({ listen }) => {
      if (disposed) return;
      const u1 = await listen<string>("dropdock://open-settings", () => {
        navigate("/settings");
      });
      if (disposed) {
        u1();
        return;
      }
      unlistenSettings = u1;

      const u2 = await listen<string>("dropdock://open-download", (ev) => {
        if (ev.payload) {
          navigate(`/downloads/${ev.payload}`);
        }
      });
      if (disposed) {
        u2();
        return;
      }
      unlistenOpenDownload = u2;

      const u3 = await listen<{ latestVersion?: string | null }>(
        "dropdock://update-available",
        (ev) => {
          if (ev.payload?.latestVersion) {
            addToast({
              title: t("settings.updates.available", {
                version: ev.payload.latestVersion,
              }),
              tone: "info",
            });
          }
        },
      );
      if (disposed) {
        u3();
        return;
      }
      unlistenUpdate = u3;
    });

    return () => {
      disposed = true;
      unlistenSettings?.();
      unlistenOpenDownload?.();
      unlistenUpdate?.();
    };
  }, [navigate, t]);

  return (
    <Switch>
      <Route path="/mini">
        <MiniWindowPage />
      </Route>
      <Route>
        <ShellLayout
          metadata={metadata}
          showDevGallery={Boolean(DevGalleryPage)}
        >
          <Suspense
            fallback={
              <div className="flex-1 flex items-center justify-center p-6">
                <p className="font-body text-body-sm text-dd-text-muted">
                  Loading…
                </p>
              </div>
            }
          >
          <Switch>
            <Route path="/">
              <DownloadsPage view="active" metadata={metadata} />
            </Route>
            <Route path="/active">
              <DownloadsPage view="active" metadata={metadata} />
            </Route>
            <Route path="/all">
              <DownloadsPage view="all" metadata={metadata} />
            </Route>
            <Route path="/paused">
              <DownloadsPage view="paused" metadata={metadata} />
            </Route>
            <Route path="/completed">
              <DownloadsPage view="completed" metadata={metadata} />
            </Route>
            <Route path="/scheduled">
              <DownloadsPage view="scheduled" metadata={metadata} />
            </Route>
            <Route path="/details">
              <DetailFilesPage />
            </Route>
            <Route path="/grabber">
              <GrabberPage />
            </Route>
            <Route path="/categories/documents">
              <CategoryPage category="documents" />
            </Route>
            <Route path="/categories/media">
              <CategoryPage category="media" />
            </Route>
            <Route path="/categories/applications">
              <CategoryPage category="applications" />
            </Route>
            <Route path="/categories/compressed">
              <CategoryPage category="compressed" />
            </Route>
            <Route path="/categories/others">
              <CategoryPage category="others" />
            </Route>
            <Route path="/downloads/:id">
              {(params) => <DownloadDetailPage id={params.id} />}
            </Route>
            <Route path="/settings">
              <SettingsPage />
            </Route>
            {DevGalleryPage ? (
              <Route path="/gallery">
                <Suspense
                  fallback={
                    <p className="font-body text-body-sm text-dd-text-muted">
                      Loading Gallery…
                    </p>
                  }
                >
                  <DevGalleryPage onBack={() => navigate("/active")} />
                </Suspense>
              </Route>
            ) : null}
            <Route>
              <NotFoundView />
            </Route>
          </Switch>
          </Suspense>
        </ShellLayout>
      </Route>
    </Switch>
  );
}

export interface AppProps {
  locationHook?: BaseLocationHook;
}

function isMiniWindowContext(): boolean {
  if (typeof window === "undefined") return false;
  const internals = (
    window as unknown as {
      __TAURI_INTERNALS__?: { metadata?: { currentWindow?: { label?: string } } };
    }
  ).__TAURI_INTERNALS__;
  if (internals?.metadata?.currentWindow?.label === "mini") {
    return true;
  }
  return window.location.hash.startsWith("#/mini");
}

export function App({ locationHook = useHashLocation }: AppProps) {
  useTheme();
  useInitializeAppData();
  const [metadata, setMetadata] = useState<AppMetadata>({
    name: "DropDock",
    version: APP_VERSION,
  });
  const miniWindow = isMiniWindowContext();

  useEffect(() => {
    let active = true;
    void fetchAppMetadata()
      .then((info) => {
        if (active) setMetadata(info);
      })
      .catch(() => {});

    if (!miniWindow) {
      void showMainWindow().catch(() => {});
    }

    const disableContextMenu = (event: MouseEvent) => {
      event.preventDefault();
    };
    window.addEventListener("contextmenu", disableContextMenu);

    return () => {
      active = false;
      window.removeEventListener("contextmenu", disableContextMenu);
    };
  }, []);

  return (
    <I18nextProvider i18n={i18n}>
      <LazyMotion features={domMax}>
        <MotionConfig reducedMotion="user">
          <ErrorBoundary>
            {miniWindow ? (
              <MiniWindowPage />
            ) : (
              <Router hook={locationHook}>
                <AppRoutes metadata={metadata} />
              </Router>
            )}
            <ToastRegion />
          </ErrorBoundary>
        </MotionConfig>
      </LazyMotion>
    </I18nextProvider>
  );
}
