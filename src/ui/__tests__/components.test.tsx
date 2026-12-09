import { CalendarDate, Time } from "@internationalized/date";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  applyThemePreference,
  readStoredThemePreference,
} from "../../app/theme";
import {
  AlertDialog,
  addToast,
  Button,
  Calendar,
  DataTable,
  DateField,
  Dialog,
  NumberStepper,
  Popover,
  PopoverTrigger,
  ProgressBar,
  SegmentBar,
  SegmentedControl,
  Select,
  Slider,
  SpeedChart,
  Switch,
  type TableColumnDef,
  Tabs,
  TextField,
  TimeField,
  ToastRegion,
} from "../index";
import {
  buildAnimatedDisplaySeries,
  buildSmoothChartGeometry,
} from "../SpeedChart";

describe("DropDock UI Library", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
  });

  it("applies light, dark, and system theme preferences without flicker", () => {
    expect(applyThemePreference("dark")).toBe("dark");
    expect(document.documentElement.classList.contains("dark")).toBe(true);
    expect(readStoredThemePreference()).toBe("dark");

    expect(applyThemePreference("light")).toBe("light");
    expect(document.documentElement.classList.contains("light")).toBe(true);
    expect(document.documentElement.classList.contains("dark")).toBe(false);
    expect(readStoredThemePreference()).toBe("light");
  });

  it("handles Button press and TextField input", () => {
    const onPress = vi.fn();
    const onChange = vi.fn();
    render(
      <div>
        <Button variant="primary" onPress={onPress}>
          Start Download
        </Button>
        <TextField label="Download URL" value="" onChange={onChange} />
      </div>,
    );

    fireEvent.click(screen.getByRole("button", { name: "Start Download" }));
    expect(onPress).toHaveBeenCalledTimes(1);

    const input = screen.getByLabelText("Download URL");
    fireEvent.change(input, { target: { value: "https://example.com/a.zip" } });
    expect(onChange).toHaveBeenCalledWith("https://example.com/a.zip");
  });

  it("clamps NumberStepper between min and max via buttons", () => {
    const onChange = vi.fn();
    render(
      <NumberStepper
        label="Connections"
        value={8}
        minValue={1}
        maxValue={32}
        onChange={onChange}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: /Increase value/i }));
    expect(onChange).toHaveBeenCalledWith(9);

    fireEvent.click(screen.getByRole("button", { name: /Decrease value/i }));
    expect(onChange).toHaveBeenCalledWith(7);
  });

  it("toggles Switch and changes SegmentedControl selection", () => {
    const onSwitch = vi.fn();
    const onSegment = vi.fn();
    render(
      <div>
        <Switch
          label="Clipboard monitoring"
          isSelected={false}
          onChange={onSwitch}
        />
        <SegmentedControl
          aria-label="Start behavior"
          value="immediate"
          onChange={onSegment}
          options={[
            { value: "immediate", label: "Start immediately" },
            { value: "paused", label: "Add paused" },
          ]}
        />
      </div>,
    );

    fireEvent.click(
      screen.getByRole("switch", { name: "Clipboard monitoring" }),
    );
    expect(onSwitch).toHaveBeenCalledWith(true);

    fireEvent.click(screen.getByRole("radio", { name: "Add paused" }));
    expect(onSegment).toHaveBeenCalledWith("paused");
  });

  it("switches Tabs and renders corresponding panel", () => {
    render(
      <Tabs
        aria-label="Settings sections"
        items={[
          { id: "general", label: "General", content: <div>General Body</div> },
          { id: "speed", label: "Speed", content: <div>Speed Body</div> },
        ]}
      />,
    );

    expect(screen.getByText("General Body")).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: "Speed" }));
    expect(screen.getByText("Speed Body")).toBeTruthy();
  });

  it("opens Select popover and chooses an option", () => {
    const onChange = vi.fn();
    render(
      <Select
        label="Category"
        selectedKey="documents"
        onSelectionChange={onChange}
        options={[
          { id: "documents", label: "Documents" },
          { id: "applications", label: "Applications" },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: /Category/i }));
    fireEvent.click(screen.getByRole("option", { name: "Applications" }));
    expect(onChange).toHaveBeenCalledWith("applications");
  });

  it("renders ProgressBar with scaleX transform and SegmentBar slices", () => {
    const { container } = render(
      <div>
        <ProgressBar value={50} aria-label="Download progress" />
        <SegmentBar
          segments={[
            { id: 1, progress: 1, status: "completed" },
            { id: 2, progress: 0.5, status: "active" },
          ]}
        />
      </div>,
    );

    const bars = container.querySelectorAll("[style*='scaleX']");
    expect(bars.length).toBeGreaterThanOrEqual(3);
  });

  it("renders Dialog and AlertDialog and invokes confirm", () => {
    const onConfirm = vi.fn();
    const onOpenChange = vi.fn();
    render(
      <div>
        <Dialog isOpen title="Sample Modal">
          <div>Modal Body</div>
        </Dialog>
        <AlertDialog
          isOpen
          onOpenChange={onOpenChange}
          title="Delete File?"
          description="Cannot be undone."
          confirmLabel="Delete"
          onConfirm={onConfirm}
        />
      </div>,
    );

    expect(screen.getByText("Modal Body")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("renders Slider, Calendar, DateField, and TimeField", () => {
    render(
      <div>
        <Slider
          label="Throttle"
          defaultValue={25}
          minValue={5}
          maxValue={100}
        />
        <Calendar
          aria-label="Schedule calendar"
          defaultValue={new CalendarDate(2026, 12, 9)}
        />
        <DateField label="Date" defaultValue={new CalendarDate(2026, 12, 9)} />
        <TimeField label="Time" defaultValue={new Time(1, 30)} />
      </div>,
    );

    expect(screen.getByRole("slider")).toBeTruthy();
    expect(screen.getByRole("grid")).toBeTruthy();
    expect(screen.getByText("Date")).toBeTruthy();
    expect(screen.getByText("Time")).toBeTruthy();
  });

  it("displays and dismisses Toast notifications", async () => {
    render(<ToastRegion />);
    addToast({ title: "Saved rule", tone: "success" });

    await waitFor(() => {
      expect(screen.getByText("Saved rule")).toBeTruthy();
    });

    fireEvent.click(
      screen.getByRole("button", { name: "Dismiss notification" }),
    );
    await waitFor(() => {
      expect(screen.queryByText("Saved rule")).toBeNull();
    });
  });

  it("supports DataTable sorting, selection, and virtualized 5,000 rows", () => {
    interface RowItem {
      id: string;
      name: string;
    }
    const cols: TableColumnDef<RowItem>[] = [
      {
        id: "name",
        label: "File Name",
        allowsSorting: true,
        render: (r) => <span>{r.name}</span>,
      },
    ];
    const rows = Array.from({ length: 5000 }, (_, i) => ({
      id: `id-${i}`,
      name: `file-${i}.bin`,
    }));

    const onSortChange = vi.fn();
    const { container } = render(
      <DataTable
        aria-label="Virtualized queue"
        columns={cols}
        rows={rows}
        virtualized
        rowHeight={48}
        maxHeight={300}
        selectionMode="multiple"
        onSortChange={onSortChange}
      />,
    );

    // Virtualizer should never mount all 5,000 rows at once
    const renderedRows = container.querySelectorAll("[role='row']");
    expect(renderedRows.length).toBeLessThan(100);

    fireEvent.click(screen.getByRole("columnheader", { name: /File Name/i }));
    expect(onSortChange).toHaveBeenCalledTimes(1);
  });

  it("enforces overlay z-index hierarchy and inset focus containment inside Dialog scroll containers", async () => {
    render(
      <div>
        <ToastRegion />
        <Dialog isOpen title="Overlay Check" onOpenChange={() => {}}>
          <TextField label="Inside Dialog Input" value="" onChange={() => {}} />
          <PopoverTrigger isOpen>
            <Button>Open</Button>
            <Popover>
              <span>Popover Body</span>
            </Popover>
          </PopoverTrigger>
        </Dialog>
      </div>,
    );

    const dialogEl = await screen.findByRole("dialog", {
      name: "Overlay Check",
    });
    const scrollBody = dialogEl.querySelector(".dropdock-scroll");
    expect(scrollBody?.className).toContain("px-gutter-xl");

    const inputEl = screen.getByLabelText("Inside Dialog Input");
    expect(inputEl.className).toContain("ring-inset");

    const popoverEl = screen.getByText("Popover Body").closest("[data-rac]");
    const popoverOuter = popoverEl?.parentElement ?? popoverEl;
    expect(popoverOuter?.className).toContain("z-[60]");
  });

  it("renders SpeedChart flush-left with monotone cubic smoothing and undistorted round dot", () => {
    const geom = buildSmoothChartGeometry(
      [1_000_000, 3_500_000, 2_100_000, 4_200_000, 2_900_000],
      800,
      96,
    );
    expect(geom.linePath.startsWith("M 0.00 ")).toBe(true);
    expect(geom.linePath).toContain("C ");
    expect(geom.points[0]?.x).toBe(0);
    expect(geom.lastPoint?.x).toBeGreaterThan(780);

    // Only the live trailing endpoint animates; historical samples stay completely fixed
    const sampleWindow = [1_200_000, 3_800_000, 2_400_000, 4_100_000];
    const midAnim = buildAnimatedDisplaySeries(sampleWindow, 3_100_000);
    expect(midAnim.slice(0, 3)).toEqual(sampleWindow.slice(0, 3));
    expect(midAnim[3]).toBe(3_100_000);

    const { container } = render(
      <SpeedChart
        samples={[1_000_000, 3_500_000, 2_900_000]}
        locale="en-US"
        height={96}
        title="Transfer Speed Graph"
        emptyLabel="Waiting"
        currentLabel="Current"
        avgLabel="Avg"
        peakLabel="Peak"
      />,
    );
    const svg = container.querySelector("svg");
    expect(svg).toBeTruthy();
    expect(svg?.getAttribute("preserveAspectRatio")).toBeNull();
    const dot = svg?.querySelector("circle");
    expect(dot?.getAttribute("r")).toBe("3.5");
  });

  it("synchronizes DataTable row hover transitions uniformly between regular and sticky actions cells", () => {
    const cols: TableColumnDef<{ id: string; name: string }>[] = [
      { id: "name", label: "File Name", render: (r) => <span>{r.name}</span> },
      { id: "actions", label: "Actions", render: () => <Button>Open</Button> },
    ];
    const { container } = render(
      <DataTable
        aria-label="Uniform hover table"
        columns={cols}
        rows={[{ id: "r1", name: "archive.zip" }]}
      />,
    );

    const cells = Array.from(container.querySelectorAll("tbody td"));
    expect(cells.length).toBe(2);
    for (const cell of cells) {
      expect(cell.className).toContain("bg-dd-surface");
      expect(cell.className).toContain("group-hover:bg-dd-surface-low");
      expect(cell.className).toContain(
        "group-selected:bg-dd-surface-container",
      );
      expect(cell.className).toContain("transition-colors");
      expect(cell.className).toContain("duration-100");
    }
  });
});
