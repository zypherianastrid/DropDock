import { CalendarDate, Time } from "@internationalized/date";
import { useMemo, useState } from "react";
import type { Selection, SortDescriptor } from "react-aria-components";
import { type ThemePreference, useTheme } from "../../app/theme";
import {
  AlertDialog,
  addToast,
  Badge,
  Button,
  Calendar,
  Card,
  ContextMenu,
  DataTable,
  DateField,
  Dialog,
  DialogTrigger,
  DropDockMark,
  EmptyState,
  IconAdd,
  IconApps,
  IconArrowBack,
  IconAutorenew,
  IconBatteryChargingFullOutline,
  IconButton,
  IconCalendarTodayOutline,
  IconCallSplit,
  IconCleaningServicesOutline,
  IconContentPaste,
  IconDeleteOutline,
  IconDeployedCodeOutline,
  IconDockToBottomOutline,
  IconDraftOutline,
  IconDragIndicator,
  IconEditCalendarOutline,
  IconExtensionOutline,
  IconFilterAltOutline,
  IconFolder,
  IconFolderOpenOutline,
  IconFolderOutline,
  IconGraphicEq,
  IconLanguage,
  IconLink,
  IconModeNightOutline,
  IconMoreHoriz,
  IconNetworkCheck,
  IconNotificationsOutline,
  IconPaletteOutline,
  IconPauseCircleOutline,
  IconPauseOutline,
  IconPlayArrow,
  IconPowerSettingsNew,
  IconRestartAlt,
  IconSettingsOutline,
  IconSpeedOutline,
  IconSwapVert,
  IconSyncOutline,
  IconTableChartOutline,
  IconUnarchiveOutline,
  IconUpload,
  IconVerifiedUserOutline,
  IconVolumeUpOutline,
  IconVpnLock,
  Kbd,
  Menu,
  type MenuEntry,
  NumberStepper,
  Popover,
  PopoverTrigger,
  ProgressBar,
  SearchField,
  SegmentBar,
  SegmentedControl,
  type SegmentSlice,
  Select,
  Skeleton,
  Slider,
  SpeedIndicator,
  Switch,
  type TableColumnDef,
  Tabs,
  TextField,
  TimeField,
  Tooltip,
} from "../../ui";

interface GalleryRow {
  id: string;
  name: string;
  sizeBytes: number;
  sizeLabel: string;
  progress: number;
  status: string;
}

const CONTEXT_MENU_ITEMS: readonly MenuEntry[] = [
  {
    id: "open",
    label: "Open File",
    icon: <IconPlayArrow className="w-4 h-4" />,
  },
  {
    id: "folder",
    label: "Open Folder",
    icon: <IconFolderOpenOutline className="w-4 h-4" />,
  },
  {
    id: "copy",
    label: "Copy URL",
    icon: <IconLink className="w-4 h-4" />,
    shortcut: "Ctrl+C",
    separatorAfter: true,
  },
  {
    id: "delete",
    label: "Remove",
    icon: <IconDeleteOutline className="w-4 h-4" />,
    shortcut: "Del",
    tone: "danger",
  },
];

export function GalleryPage({ onBack }: { onBack: () => void }) {
  const { preference, setPreference } = useTheme();
  const [urlValue, setUrlValue] = useState(
    "https://releases.ubuntu.com/24.04/ubuntu-24.04.1-desktop-arm64.iso",
  );
  const [searchValue, setSearchValue] = useState("");
  const [connections, setConnections] = useState(8);
  const [autoRoute, setAutoRoute] = useState(true);
  const [adaptiveThrottle, setAdaptiveThrottle] = useState(false);
  const [startMode, setStartMode] = useState("immediate");
  const [category, setCategory] = useState("applications");
  const [throttlePct, setThrottlePct] = useState(25);
  const [modalOpen, setModalOpen] = useState(false);
  const [alertOpen, setAlertOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [lastAction, setLastAction] = useState("None");
  const [selectedKeys, setSelectedKeys] = useState<Selection>(
    new Set(["row-1"]),
  );
  const [sortDescriptor, setSortDescriptor] = useState<SortDescriptor>({
    column: "name",
    direction: "ascending",
  });
  const [dateVal, setDateVal] = useState(new CalendarDate(2026, 12, 9));
  const [timeVal, setTimeVal] = useState(new Time(1, 0));

  const [segments, setSegments] = useState<SegmentSlice[]>([
    { id: 1, progress: 1, status: "completed" },
    { id: 2, progress: 0.82, status: "active" },
    { id: 3, progress: 0.74, status: "active" },
    { id: 4, progress: 0.61, status: "active" },
    { id: 5, progress: 0.45, status: "active" },
    { id: 6, progress: 0.3, status: "paused" },
    { id: 7, progress: 0.15, status: "active" },
    { id: 8, progress: 0.08, status: "error" },
  ]);

  const sampleRows: GalleryRow[] = useMemo(() => {
    const base: GalleryRow[] = [
      {
        id: "row-1",
        name: "ubuntu-24.04-desktop-amd64.iso",
        sizeBytes: 2_600_000_000,
        sizeLabel: "2.6 GB",
        progress: 68,
        status: "Downloading",
      },
      {
        id: "row-2",
        name: "figma-desktop-win-x64.exe",
        sizeBytes: 186_400_000,
        sizeLabel: "186.4 MB",
        progress: 100,
        status: "Completed",
      },
      {
        id: "row-3",
        name: "blender-4.3.0-windows-x64.msi",
        sizeBytes: 331_000_000,
        sizeLabel: "331 MB",
        progress: 78,
        status: "Paused",
      },
    ];
    const dir = sortDescriptor.direction === "descending" ? -1 : 1;
    return [...base].sort((a, b) => {
      if (sortDescriptor.column === "size") {
        return (a.sizeBytes - b.sizeBytes) * dir;
      }
      return a.name.localeCompare(b.name) * dir;
    });
  }, [sortDescriptor]);

  const virtualRows: GalleryRow[] = useMemo(
    () =>
      Array.from({ length: 5000 }, (_, idx) => ({
        id: `virt-${idx + 1}`,
        name: `archive-bundle-${String(idx + 1).padStart(4, "0")}.tar.zst`,
        sizeBytes: (idx + 1) * 1024 * 1024,
        sizeLabel: `${idx + 1} MB`,
        progress: (idx * 7) % 101,
        status: idx % 5 === 0 ? "Completed" : "Queued",
      })),
    [],
  );

  const columns: TableColumnDef<GalleryRow>[] = [
    {
      id: "name",
      label: "File Name",
      allowsSorting: true,
      allowsResizing: true,
      render: (row) => (
        <span className="font-body text-body-md text-dd-text">{row.name}</span>
      ),
    },
    {
      id: "progress",
      label: "Progress",
      render: (row) => (
        <div className="w-36 flex flex-col gap-1">
          <ProgressBar
            value={row.progress}
            aria-label={row.name}
            tone={row.progress === 100 ? "success" : "primary"}
          />
          <span className="font-body text-body-sm text-dd-text-muted tabular-nums">
            {row.progress}% · {row.status}
          </span>
        </div>
      ),
    },
    {
      id: "size",
      label: "Size",
      allowsSorting: true,
      align: "right",
      render: (row) => (
        <span className="font-body text-body-md text-dd-text tabular-nums">
          {row.sizeLabel}
        </span>
      ),
    },
  ];

  return (
    <div className="flex flex-col gap-gutter-xl pb-section">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-gutter-md">
        <div className="flex items-center gap-gutter-md">
          <h1 className="font-headline text-headline-lg text-dd-text">
            Component Gallery
          </h1>
          <Badge>Dev Only</Badge>
        </div>

        <div className="flex flex-wrap items-center gap-gutter-md">
          <SegmentedControl<ThemePreference>
            aria-label="Theme preference"
            value={preference}
            onChange={setPreference}
            options={[
              { value: "light", label: "Light" },
              { value: "dark", label: "Dark" },
              { value: "system", label: "System" },
            ]}
          />
          <Button variant="secondary" onPress={onBack}>
            Back to Workspace
          </Button>
        </div>
      </div>

      {/* Buttons, Badges & Keycaps */}
      <Card
        title="Buttons, Badges & Keycaps"
        description="Primary, secondary, ghost, danger, icon actions, and status badges."
      >
        <div className="flex flex-wrap items-center gap-gutter-md">
          <Button variant="primary">
            <IconAdd aria-hidden="true" className="w-4 h-4" />
            <span>Start Download</span>
          </Button>
          <Button variant="secondary">
            <IconPauseOutline aria-hidden="true" className="w-4 h-4" />
            <span>Pause All</span>
          </Button>
          <Button variant="ghost">Cancel</Button>
          <Button variant="danger">Delete</Button>
          <Tooltip content="Tooltip with shortcut" shortcut="Ctrl+K">
            <IconButton aria-label="Sample icon action" tooltip={false}>
              <IconSettingsOutline className="w-4 h-4" />
            </IconButton>
          </Tooltip>
          <Badge variant="neutral">8 threads</Badge>
          <Badge variant="success">
            <IconVerifiedUserOutline
              aria-hidden="true"
              className="w-3.5 h-3.5"
            />
            <span>SHA-256 Verified</span>
          </Badge>
          <Badge variant="warning">Single-stream</Badge>
          <Badge variant="error">Hash Mismatch</Badge>
          <SpeedIndicator speedText="42.8 MB/s" active />
          <span className="inline-flex items-center gap-1">
            <Kbd>Ctrl</Kbd>
            <Kbd>K</Kbd>
          </span>
        </div>
      </Card>

      {/* Form Controls */}
      <div className="grid grid-cols-2 gap-gutter-lg">
        <Card
          title="Inputs & Selectors"
          description="TextField, SearchField, NumberStepper, Select, and Slider."
        >
          <div className="flex flex-col gap-gutter-lg">
            <TextField
              label="Download URL"
              mono
              value={urlValue}
              onChange={setUrlValue}
              leadingIcon={<IconLink className="w-4 h-4" />}
            />
            <TextField
              label="Save Location"
              mono
              isReadOnly
              value="C:\Users\Administrator\Downloads\Applications"
              leadingIcon={<IconFolder className="w-4 h-4 text-folder-blue" />}
            />
            <SearchField
              value={searchValue}
              onChange={setSearchValue}
              placeholder="Filter gallery..."
            />
            <div className="grid grid-cols-2 gap-gutter-md items-end">
              <NumberStepper
                label="Connections per download"
                value={connections}
                onChange={setConnections}
                minValue={1}
                maxValue={32}
              />
              <Select
                label="Category"
                selectedKey={category}
                onSelectionChange={setCategory}
                options={[
                  { id: "documents", label: "Documents" },
                  { id: "media", label: "Video" },
                  { id: "applications", label: "Applications" },
                  { id: "compressed", label: "Compressed" },
                  { id: "others", label: "Others" },
                ]}
              />
            </div>
            <Slider
              label="Adaptive call bandwidth limit"
              value={throttlePct}
              onChange={setThrottlePct}
              minValue={5}
              maxValue={100}
              step={5}
              formatValue={(v) => `${v}%`}
            />
          </div>
        </Card>

        <Card
          title="Switches, Segmented & Progress"
          description="Standard, label, and description switches; segmented controls; scaleX progress bars."
        >
          <div className="flex flex-col gap-gutter-lg">
            <Switch
              variant="description"
              icon={<IconCallSplit className="w-4 h-4" />}
              label="Apply automated routing rule"
              description="Matched .iso extension -> Applications"
              isSelected={autoRoute}
              onChange={setAutoRoute}
            />
            <Switch
              variant="label"
              icon={<IconSpeedOutline className="w-4 h-4" />}
              label="Adaptive throttling during calls"
              isSelected={adaptiveThrottle}
              onChange={setAdaptiveThrottle}
            />
            <SegmentedControl
              label="Start Behavior"
              fullWidth
              value={startMode}
              onChange={setStartMode}
              options={[
                { value: "immediate", label: "Start immediately" },
                { value: "paused", label: "Add paused" },
                { value: "schedule", label: "Schedule" },
              ]}
            />
            <div className="flex flex-col gap-gutter-sm">
              <div className="flex items-center justify-between">
                <span className="font-label text-label-md text-dd-text">
                  Multi-Segment Bar (8 threads)
                </span>
                <Button
                  size="sm"
                  variant="secondary"
                  onPress={() =>
                    setSegments((prev) =>
                      prev.map((s) => ({
                        ...s,
                        progress:
                          s.status === "completed"
                            ? 1
                            : Math.min(
                                1,
                                Number((s.progress + 0.12).toFixed(2)),
                              ),
                      })),
                    )
                  }
                >
                  Advance Segments
                </Button>
              </div>
              <SegmentBar segments={segments} height="md" />
              <ProgressBar value={68} size="md" aria-label="Overall progress" />
            </div>
          </div>
        </Card>
      </div>

      {/* Overlays, Menus, Toasts & Date/Time */}
      <div className="grid grid-cols-2 gap-gutter-lg">
        <Card
          title="Overlays, Menus & Toasts"
          description="Modal, AlertDialog, Drawer, Menu, Popover, ContextMenu, and Toast notifications."
        >
          <div className="flex flex-col gap-gutter-lg">
            <div className="flex flex-wrap items-center gap-gutter-sm">
              <Button variant="secondary" onPress={() => setModalOpen(true)}>
                Open Modal
              </Button>
              <Button variant="secondary" onPress={() => setDrawerOpen(true)}>
                Open Drawer
              </Button>
              <Button variant="secondary" onPress={() => setAlertOpen(true)}>
                Open AlertDialog
              </Button>
              <Menu
                trigger={
                  <Button variant="secondary" aria-label="Open sample menu">
                    <IconMoreHoriz aria-hidden="true" className="w-4 h-4" />
                    <span>Menu</span>
                  </Button>
                }
                items={CONTEXT_MENU_ITEMS}
                onAction={(id) => setLastAction(id)}
              />
              <PopoverTrigger>
                <Button variant="secondary">Popover</Button>
                <Popover>
                  <p className="font-body text-body-sm text-dd-text max-w-56">
                    Popovers anchor to their trigger and animate with
                    surface-enter (180ms).
                  </p>
                </Popover>
              </PopoverTrigger>
            </div>

            <div className="flex flex-wrap items-center gap-gutter-sm">
              <Button
                size="sm"
                variant="secondary"
                onPress={() =>
                  addToast({
                    title: "Download complete",
                    description: "ubuntu-24.04-desktop-amd64.iso verified.",
                    tone: "success",
                  })
                }
              >
                Success Toast
              </Button>
              <Button
                size="sm"
                variant="secondary"
                onPress={() =>
                  addToast({
                    title: "Network interrupted",
                    description: "Retrying segment #4 with backoff.",
                    tone: "warning",
                  })
                }
              >
                Warning Toast
              </Button>
              <Button
                size="sm"
                variant="secondary"
                onPress={() =>
                  addToast({
                    title: "Checksum mismatch",
                    description: "Expected SHA-256 did not match.",
                    tone: "error",
                  })
                }
              >
                Error Toast
              </Button>
            </div>

            <ContextMenu
              items={CONTEXT_MENU_ITEMS}
              onAction={(id) => setLastAction(id)}
              className="rounded-lg border border-dashed border-dd-outline p-gutter-lg bg-dd-surface-low"
            >
              <p className="font-body text-body-sm text-dd-text">
                Right-click here (or press <Kbd>Shift</Kbd>+<Kbd>F10</Kbd>) to
                test ContextMenu. Last action:{" "}
                <span className="font-mono">{lastAction}</span>
              </p>
            </ContextMenu>
          </div>
        </Card>

        <Card
          title="Calendar, Date & Time"
          description="Accessible date/time segment inputs and calendar grid without native pickers."
        >
          <div className="flex flex-wrap items-start gap-gutter-lg">
            <Calendar
              aria-label="Scheduled date"
              value={dateVal}
              onChange={setDateVal}
            />
            <div className="flex flex-col gap-gutter-md">
              <DateField
                label="Start Date"
                value={dateVal}
                onChange={(v) => {
                  if (v) setDateVal(v);
                }}
              />
              <TimeField
                label="Off-peak Start"
                value={timeVal}
                onChange={(v) => {
                  if (v) setTimeVal(v);
                }}
              />
            </div>
          </div>
        </Card>
      </div>

      {/* Tabs, Skeleton & EmptyState */}
      <Card title="Tabs, Card Variants, Skeleton, EmptyState & Iconography">
        <Tabs
          aria-label="Gallery tabs"
          variant="with-icon"
          items={[
            {
              id: "cards",
              label: "Card Variants",
              icon: <IconApps className="w-4 h-4" />,
              content: (
                <div className="grid grid-cols-3 gap-gutter-md">
                  <Card variant="outlined" title="Outlined">
                    <p className="font-body text-body-sm text-dd-text-muted">
                      Hairline 1px border surface.
                    </p>
                  </Card>
                  <Card variant="elevated" title="Elevated">
                    <p className="font-body text-body-sm text-dd-text-muted">
                      Subtle neutral shadow card.
                    </p>
                  </Card>
                  <Card variant="interactive" title="Interactive">
                    <p className="font-body text-body-sm text-dd-text-muted">
                      Hover shifts surface and outline.
                    </p>
                  </Card>
                </div>
              ),
            },
            {
              id: "loading",
              label: "Skeleton & Empty",
              icon: <IconSpeedOutline className="w-4 h-4" />,
              content: (
                <div className="grid grid-cols-2 gap-gutter-lg items-center">
                  <div className="flex flex-col gap-gutter-sm">
                    <Skeleton className="h-5 w-48" />
                    <Skeleton className="h-3 w-full" />
                    <Skeleton className="h-3 w-4/5" />
                  </div>
                  <EmptyState
                    icon={<DropDockMark className="w-8 h-8" />}
                    title="No queued items"
                    description="Add a URL to schedule an off-peak download."
                  />
                </div>
              ),
            },
            {
              id: "icons",
              label: "Iconography",
              icon: <IconPaletteOutline className="w-4 h-4" />,
              content: (
                <div className="flex flex-wrap items-center gap-gutter-md text-dd-text-muted">
                  <IconArrowBack className="w-4 h-4" />
                  <IconAutorenew className="w-4 h-4" />
                  <IconBatteryChargingFullOutline className="w-4 h-4" />
                  <IconCalendarTodayOutline className="w-4 h-4" />
                  <IconCleaningServicesOutline className="w-4 h-4" />
                  <IconContentPaste className="w-4 h-4" />
                  <IconDeployedCodeOutline className="w-4 h-4" />
                  <IconDockToBottomOutline className="w-4 h-4" />
                  <IconDraftOutline className="w-4 h-4" />
                  <IconDragIndicator className="w-4 h-4" />
                  <IconEditCalendarOutline className="w-4 h-4" />
                  <IconExtensionOutline className="w-4 h-4" />
                  <IconFilterAltOutline className="w-4 h-4" />
                  <IconFolderOutline className="w-4 h-4" />
                  <IconGraphicEq className="w-4 h-4" />
                  <IconLanguage className="w-4 h-4" />
                  <IconModeNightOutline className="w-4 h-4" />
                  <IconNetworkCheck className="w-4 h-4" />
                  <IconNotificationsOutline className="w-4 h-4" />
                  <IconPauseCircleOutline className="w-4 h-4" />
                  <IconPowerSettingsNew className="w-4 h-4" />
                  <IconRestartAlt className="w-4 h-4" />
                  <IconSwapVert className="w-4 h-4" />
                  <IconSyncOutline className="w-4 h-4" />
                  <IconTableChartOutline className="w-4 h-4" />
                  <IconUnarchiveOutline className="w-4 h-4" />
                  <IconUpload className="w-4 h-4" />
                  <IconVolumeUpOutline className="w-4 h-4" />
                  <IconVpnLock className="w-4 h-4" />
                  <DialogTrigger>
                    <Button size="sm" variant="secondary">
                      Quick Info Dialog
                    </Button>
                    <Dialog title="Icon Set Info">
                      <p className="font-body text-body-sm text-dd-text">
                        All icons are locally bundled Material Symbols SVGs.
                      </p>
                    </Dialog>
                  </DialogTrigger>
                </div>
              ),
            },
          ]}
        />
      </Card>

      {/* Interactive Table + Virtualized 5,000-row Table */}
      <Card
        title="DataTable (Multi-Select, Sortable, Resizable) & 5,000-Row Virtualizer"
        description="Keyboard navigable tables built on React Aria Table & Virtualizer."
      >
        <div className="flex flex-col gap-gutter-xl">
          <DataTable
            aria-label="Sample downloads table"
            columns={columns}
            rows={sampleRows}
            selectionMode="multiple"
            selectedKeys={selectedKeys}
            onSelectionChange={setSelectedKeys}
            sortDescriptor={sortDescriptor}
            onSortChange={setSortDescriptor}
          />

          <div className="flex flex-col gap-gutter-sm">
            <span className="font-label text-label-md text-dd-text">
              Virtualized 5,000-Row Stress Grid
            </span>
            <DataTable
              aria-label="Virtualized 5000 rows table"
              columns={columns}
              rows={virtualRows}
              virtualized
              rowHeight={56}
              maxHeight={260}
              selectionMode="multiple"
            />
          </div>
        </div>
      </Card>

      <Dialog
        isOpen={modalOpen}
        onOpenChange={setModalOpen}
        title="Sample Modal Dialog"
        description="Enters in 180ms and exits in 120ms with focus trapping and Escape handling."
        footer={
          <>
            <Button variant="secondary" onPress={() => setModalOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" onPress={() => setModalOpen(false)}>
              Confirm
            </Button>
          </>
        }
      >
        <p className="font-body text-body-md text-dd-text">
          Modal content inherits all theme tokens cleanly in both Light and Dark
          mode.
        </p>
      </Dialog>

      <Dialog
        isOpen={drawerOpen}
        onOpenChange={setDrawerOpen}
        variant="drawer"
        title="Inspector Drawer"
        description="Slide-in sheet variant for detail inspection."
        footer={
          <Button variant="primary" onPress={() => setDrawerOpen(false)}>
            Done
          </Button>
        }
      >
        <p className="font-body text-body-md text-dd-text">
          Drawer content renders with custom thin overlay scrollbars.
        </p>
      </Dialog>

      <AlertDialog
        isOpen={alertOpen}
        onOpenChange={setAlertOpen}
        title="Reset Settings?"
        description="This will restore all DropDock preferences to defaults."
        confirmLabel="Reset"
        tone="danger"
        onConfirm={() =>
          addToast({
            title: "Confirmed alert action",
            tone: "info",
          })
        }
      />
    </div>
  );
}
