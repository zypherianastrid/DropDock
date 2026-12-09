import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { useAppStore } from "../stores/appStore";
import { initI18n, setAppLocale } from "./i18n";
import { PowerCountdownDialog } from "./PowerCountdownDialog";

describe("PowerCountdownDialog", () => {
  beforeAll(async () => {
    MotionGlobalConfig.skipAnimations = true;
    await initI18n();
  });

  afterEach(async () => {
    cleanup();
    vi.restoreAllMocks();
    useAppStore.setState({
      powerCountdown: null,
    });
    await setAppLocale("en-US");
  });

  it("renders nothing when powerCountdown is null", () => {
    useAppStore.setState({ powerCountdown: null });
    render(<PowerCountdownDialog />);
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("shows active countdown details and calls cancelPowerCountdown when cancelled", async () => {
    const cancelSpy = vi.fn().mockResolvedValue(true);
    useAppStore.setState({
      powerCountdown: {
        action: "shutDown",
        remainingSeconds: 28,
      },
      cancelPowerCountdown: cancelSpy,
    });

    render(<PowerCountdownDialog />);

    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toBeTruthy();
    expect(screen.getByText("28s remaining")).toBeTruthy();
    expect(screen.getByText("Shut down PC")).toBeTruthy();

    const cancelBtn = screen.getByRole("button", { name: /Cancel/i });
    fireEvent.click(cancelBtn);

    await waitFor(() => {
      expect(cancelSpy).toHaveBeenCalledTimes(1);
    });
  });
});
