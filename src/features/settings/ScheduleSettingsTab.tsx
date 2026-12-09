import { useTranslation } from "react-i18next";
import type {
  AppSettings_Serialize,
  QueueCompletionAction,
  Weekday,
} from "../../lib/bindings";
import {
  addToast,
  Button,
  Card,
  IconBatteryChargingFullOutline,
  IconPowerSettingsNew,
  IconScheduleOutline,
  Select,
  Switch,
  TimeField,
} from "../../ui";
import { formatTime24, parseTime24, SettingsRow } from "./SettingsRow";

export interface ScheduleSettingsTabProps {
  settings: AppSettings_Serialize;
  onPatch: (patch: Partial<AppSettings_Serialize>) => void;
}

const WEEKDAY_ORDER: readonly Weekday[] = [
  "mon",
  "tue",
  "wed",
  "thu",
  "fri",
  "sat",
  "sun",
];

export function ScheduleSettingsTab({
  settings,
  onPatch,
}: ScheduleSettingsTabProps) {
  const { t } = useTranslation();

  const toggleDay = (day: Weekday) => {
    const active = settings.scheduleActiveDays.includes(day);
    if (active) {
      if (settings.scheduleActiveDays.length <= 1) {
        addToast({
          title: t("settings.schedule.minOneDay"),
          tone: "warning",
        });
        return;
      }
      onPatch({
        scheduleActiveDays: settings.scheduleActiveDays.filter(
          (d) => d !== day,
        ),
      });
    } else {
      const nextSet = new Set([...settings.scheduleActiveDays, day]);
      const ordered = WEEKDAY_ORDER.filter((d) => nextSet.has(d));
      onPatch({ scheduleActiveDays: ordered });
    }
  };

  return (
    <div className="flex flex-col gap-gutter-xl">
      <Card
        variant="outlined"
        title={t("settings.schedule.title")}
        description={t("settings.schedule.subtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconScheduleOutline className="w-4 h-4" />}
            title={t("settings.schedule.windowEnabled")}
            description={t("settings.schedule.windowEnabledDesc")}
          >
            <Switch
              aria-label={t("settings.schedule.windowEnabled")}
              isSelected={settings.scheduleWindowEnabled}
              onChange={(scheduleWindowEnabled) =>
                onPatch({ scheduleWindowEnabled })
              }
            />
          </SettingsRow>

          <div className="py-gutter-md grid grid-cols-1 sm:grid-cols-2 gap-gutter-lg">
            <TimeField
              label={t("settings.schedule.startTime")}
              hourCycle={24}
              value={parseTime24(settings.scheduleStartTime)}
              isDisabled={!settings.scheduleWindowEnabled}
              onChange={(value) => {
                if (value) {
                  onPatch({ scheduleStartTime: formatTime24(value) });
                }
              }}
            />
            <TimeField
              label={t("settings.schedule.stopTime")}
              hourCycle={24}
              value={parseTime24(settings.scheduleStopTime)}
              isDisabled={!settings.scheduleWindowEnabled}
              onChange={(value) => {
                if (value) {
                  onPatch({ scheduleStopTime: formatTime24(value) });
                }
              }}
            />
          </div>

          <div className="py-gutter-md last:pb-0 flex flex-col gap-gutter-sm">
            <div>
              <p className="font-label text-label-lg text-dd-text">
                {t("settings.schedule.activeDays")}
              </p>
              <p className="font-body text-body-sm text-dd-text-muted">
                {t("settings.schedule.activeDaysDesc")}
              </p>
            </div>
            <div className="flex flex-wrap gap-gutter-sm pt-gutter-xs">
              {WEEKDAY_ORDER.map((day) => {
                const isSelected = settings.scheduleActiveDays.includes(day);
                return (
                  <Button
                    key={day}
                    size="sm"
                    variant={isSelected ? "primary" : "secondary"}
                    aria-pressed={isSelected}
                    onPress={() => toggleDay(day)}
                    className="min-w-[54px] justify-center"
                  >
                    {t(`settings.schedule.days.${day}`)}
                  </Button>
                );
              })}
            </div>
          </div>
        </div>
      </Card>

      <Card
        variant="outlined"
        title={t("settings.schedule.powerTitle")}
        description={t("settings.schedule.powerSubtitle")}
        className="p-gutter-xl"
      >
        <div className="flex flex-col divide-y divide-dd-border">
          <SettingsRow
            icon={<IconPowerSettingsNew className="w-4 h-4" />}
            title={t("settings.schedule.onCompletion")}
            description={t("settings.schedule.onCompletionDesc")}
          >
            <Select<QueueCompletionAction>
              aria-label={t("settings.schedule.onCompletion")}
              selectedKey={settings.onQueueCompletion}
              onSelectionChange={(onQueueCompletion) =>
                onPatch({ onQueueCompletion })
              }
              options={[
                {
                  id: "doNothing",
                  label: t("settings.schedule.actionDoNothing"),
                },
                { id: "sleep", label: t("settings.schedule.actionSleep") },
                {
                  id: "hibernate",
                  label: t("settings.schedule.actionHibernate"),
                },
                {
                  id: "shutDown",
                  label: t("settings.schedule.actionShutDown"),
                },
                {
                  id: "closeApp",
                  label: t("settings.schedule.actionCloseApp"),
                },
              ]}
              className="w-56"
            />
          </SettingsRow>

          <SettingsRow
            icon={<IconBatteryChargingFullOutline className="w-4 h-4" />}
            title={t("settings.schedule.pauseOnBattery")}
            description={t("settings.schedule.pauseOnBatteryDesc")}
          >
            <Switch
              aria-label={t("settings.schedule.pauseOnBattery")}
              isSelected={settings.pauseOnBatteryPower}
              onChange={(pauseOnBatteryPower) =>
                onPatch({ pauseOnBatteryPower })
              }
            />
          </SettingsRow>
        </div>
      </Card>
    </div>
  );
}
