import type { SVGProps } from "react";

export function DropDockMark(props: SVGProps<SVGSVGElement>) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 100 100"
      role="img"
      aria-label="DropDock"
      {...props}
    >
      <g className="fill-light-on-surface dark:fill-dark-on-surface">
        <path d="M 35 10 H 20 A 10 10 0 0 0 10 20 V 47 H 22 V 24 A 2 2 0 0 1 24 22 H 35 Z" />
        <path d="M 56.5 10.5 A 40 40 0 0 1 89.9 47 H 77.8 A 28 28 0 0 0 56.5 22.8 Z" />
        <path d="M 10 53 V 80 A 10 10 0 0 0 20 90 H 50 A 40 40 0 0 0 89.9 53 H 77.8 A 28 28 0 0 1 50 78 H 24 A 2 2 0 0 1 22 76 V 53 Z" />
        <path d="M 40.8 10 H 51.2 V 51 H 40.8 Z" />
      </g>
      <path
        d="M 34.5 41.5 L 46 53 L 57.5 41.5"
        fill="none"
        className="stroke-light-on-surface dark:stroke-dark-on-surface"
        strokeWidth="10"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M 31 53 V 64.5 A 5 5 0 0 0 36 69.5 H 56 A 5 5 0 0 0 61 64.5 V 53"
        fill="none"
        stroke="var(--dd-primary)"
        strokeWidth="6.5"
        strokeLinecap="butt"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function DropDockMarkMono(props: SVGProps<SVGSVGElement>) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 100 100"
      role="img"
      aria-label="DropDock"
      {...props}
    >
      <g fill="currentColor">
        <path d="M 35 10 H 20 A 10 10 0 0 0 10 20 V 47 H 22 V 24 A 2 2 0 0 1 24 22 H 35 Z" />
        <path d="M 56.5 10.5 A 40 40 0 0 1 89.9 47 H 77.8 A 28 28 0 0 0 56.5 22.8 Z" />
        <path d="M 10 53 V 80 A 10 10 0 0 0 20 90 H 50 A 40 40 0 0 0 89.9 53 H 77.8 A 28 28 0 0 1 50 78 H 24 A 2 2 0 0 1 22 76 V 53 Z" />
        <path d="M 40.8 10 H 51.2 V 51 H 40.8 Z" />
      </g>
      <path
        d="M 34.5 41.5 L 46 53 L 57.5 41.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="10"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M 31 53 V 64.5 A 5 5 0 0 0 36 69.5 H 56 A 5 5 0 0 0 61 64.5 V 53"
        fill="none"
        stroke="currentColor"
        strokeWidth="6.5"
        strokeLinecap="butt"
        strokeLinejoin="round"
      />
    </svg>
  );
}
