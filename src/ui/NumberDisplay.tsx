import NumberFlow, { useIsSupported } from "@number-flow/react";

export interface AnimatedNumberProps {
  value: number;
  locales?: string;
  maximumFractionDigits?: number;
  minimumFractionDigits?: number;
  prefix?: string;
  suffix?: string;
  className?: string;
}

function canUseNumberFlowElement(): boolean {
  if (
    typeof document === "undefined" ||
    typeof customElements === "undefined"
  ) {
    return false;
  }
  const ctor = customElements.get("number-flow-react") as
    | { prototype?: { willUpdate?: unknown } }
    | undefined;
  return typeof ctor?.prototype?.willUpdate === "function";
}

export function AnimatedNumber({
  value,
  locales = "en-US",
  maximumFractionDigits = 0,
  minimumFractionDigits = 0,
  prefix,
  suffix,
  className = "",
}: AnimatedNumberProps) {
  const safeValue = Number.isFinite(value) ? value : 0;
  const supported = useIsSupported() && canUseNumberFlowElement();

  if (!supported) {
    const formatted = new Intl.NumberFormat(locales, {
      maximumFractionDigits,
      minimumFractionDigits,
    }).format(safeValue);
    return (
      <span className={`tabular-nums ${className}`}>
        {prefix ?? ""}
        {formatted}
        {suffix ?? ""}
      </span>
    );
  }

  return (
    <NumberFlow
      value={safeValue}
      locales={locales}
      format={{
        maximumFractionDigits,
        minimumFractionDigits,
      }}
      prefix={prefix}
      suffix={suffix}
      respectMotionPreference
      className={`tabular-nums ${className}`}
    />
  );
}

const JEDEC_UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

export function decomposeBytes(bytes: number): {
  value: number;
  unit: string;
  decimals: number;
} {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return { value: 0, unit: "B", decimals: 0 };
  }
  let unitIdx = 0;
  let scaled = bytes;
  while (scaled >= 1024 && unitIdx < JEDEC_UNITS.length - 1) {
    scaled /= 1024;
    unitIdx += 1;
  }
  const decimals = unitIdx >= 2 ? 1 : 0;
  const factor = 10 ** decimals;
  return {
    value: Math.round(scaled * factor) / factor,
    unit: JEDEC_UNITS[unitIdx] ?? "B",
    decimals,
  };
}

export function AnimatedBytes({
  bytes,
  locales = "en-US",
  perSecond = false,
  className = "",
}: {
  bytes: number;
  locales?: string;
  perSecond?: boolean;
  className?: string;
}) {
  const { value, unit, decimals } = decomposeBytes(bytes);
  return (
    <AnimatedNumber
      value={value}
      locales={locales}
      maximumFractionDigits={decimals}
      minimumFractionDigits={decimals}
      suffix={` ${unit}${perSecond ? "/s" : ""}`}
      className={className}
    />
  );
}
