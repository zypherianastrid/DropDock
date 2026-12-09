import { createTV } from "tailwind-variants";

export const tv = createTV({
  twMergeConfig: {
    extend: {
      classGroups: {
        "font-size": [
          {
            text: [
              "headline-lg",
              "headline-lg-mobile",
              "headline-md",
              "title-md",
              "title-sm",
              "body-md",
              "body-sm",
              "label-lg",
              "label-md",
              "label-sm",
              "mono-sm",
            ],
          },
        ],
      },
    },
  },
});
