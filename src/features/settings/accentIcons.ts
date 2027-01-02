import type { ComponentType, SVGProps } from "react";
import type { AccentColor } from "../../app/theme";
import IconAnchor from "~icons/material-symbols/anchor";
import IconBeachAccessOutline from "~icons/material-symbols/beach-access-outline";
import IconBoltOutline from "~icons/material-symbols/bolt-outline";
import IconBuildOutline from "~icons/material-symbols/build-outline";
import IconBubbleChartOutline from "~icons/material-symbols/bubble-chart-outline";
import IconCable from "~icons/material-symbols/cable";
import IconCloudOutline from "~icons/material-symbols/cloud-outline";
import IconCoffeeOutline from "~icons/material-symbols/coffee-outline";
import IconCompost from "~icons/material-symbols/compost";
import IconCrownOutline from "~icons/material-symbols/crown-outline";
import IconDiamondOutline from "~icons/material-symbols/diamond-outline";
import IconEcoOutline from "~icons/material-symbols/eco-outline";
import IconEditOutline from "~icons/material-symbols/edit-outline";
import IconEnergySavingsLeafOutline from "~icons/material-symbols/energy-savings-leaf-outline";
import IconFavoriteOutline from "~icons/material-symbols/favorite-outline";
import IconFilterVintageOutline from "~icons/material-symbols/filter-vintage-outline";
import IconFlare from "~icons/material-symbols/flare";
import IconForestOutline from "~icons/material-symbols/forest-outline";
import IconGrain from "~icons/material-symbols/grain";
import IconGrass from "~icons/material-symbols/grass";
import IconHardwareOutline from "~icons/material-symbols/hardware-outline";
import IconHexagonOutline from "~icons/material-symbols/hexagon-outline";
import IconLandscapeOutline from "~icons/material-symbols/landscape-outline";
import IconLayersOutline from "~icons/material-symbols/layers-outline";
import IconLocalFireDepartmentOutline from "~icons/material-symbols/local-fire-department-outline";
import IconLocalFloristOutline from "~icons/material-symbols/local-florist-outline";
import IconMilitaryTechOutline from "~icons/material-symbols/military-tech-outline";
import IconNightsStayOutline from "~icons/material-symbols/nights-stay-outline";
import IconNutrition from "~icons/material-symbols/nutrition";
import IconParkOutline from "~icons/material-symbols/park-outline";
import IconPottedPlantOutline from "~icons/material-symbols/potted-plant-outline";
import IconSailing from "~icons/material-symbols/sailing";
import IconSpaOutline from "~icons/material-symbols/spa-outline";
import IconStarsOutline from "~icons/material-symbols/stars-outline";
import IconVolunteerActivismOutline from "~icons/material-symbols/volunteer-activism-outline";
import IconWaterDropOutline from "~icons/material-symbols/water-drop-outline";
import IconWaves from "~icons/material-symbols/waves";
import IconWbSunnyOutline from "~icons/material-symbols/wb-sunny-outline";
import IconWbTwilight from "~icons/material-symbols/wb-twilight";
import IconWineBar from "~icons/material-symbols/wine-bar";

export type AccentIconComponent = ComponentType<SVGProps<SVGSVGElement>>;

export const ACCENT_ICONS: Record<AccentColor, AccentIconComponent> = {
  indigo: IconNightsStayOutline,
  blue: IconBoltOutline,
  emerald: IconDiamondOutline,
  teal: IconWaves,
  amber: IconWbSunnyOutline,
  rose: IconLocalFloristOutline,
  graphite: IconEditOutline,
  navy: IconAnchor,
  sapphire: IconStarsOutline,
  azure: IconWbTwilight,
  cerulean: IconSailing,
  sky: IconCloudOutline,
  cyan: IconWaterDropOutline,
  lagoon: IconBeachAccessOutline,
  jade: IconSpaOutline,
  mint: IconEcoOutline,
  pine: IconParkOutline,
  forest: IconForestOutline,
  sage: IconGrass,
  olive: IconEnergySavingsLeafOutline,
  moss: IconCompost,
  ochre: IconLandscapeOutline,
  gold: IconCrownOutline,
  copper: IconCable,
  terracotta: IconPottedPlantOutline,
  rust: IconBuildOutline,
  crimson: IconLocalFireDepartmentOutline,
  ruby: IconFavoriteOutline,
  coral: IconBubbleChartOutline,
  cherry: IconNutrition,
  magenta: IconFlare,
  blush: IconVolunteerActivismOutline,
  plum: IconWineBar,
  berry: IconGrain,
  violet: IconFilterVintageOutline,
  amethyst: IconHexagonOutline,
  slate: IconLayersOutline,
  espresso: IconCoffeeOutline,
  bronze: IconMilitaryTechOutline,
  steel: IconHardwareOutline,
};
