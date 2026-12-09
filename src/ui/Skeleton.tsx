export interface SkeletonProps {
  className?: string;
}

export function Skeleton({ className = "h-4 w-full" }: SkeletonProps) {
  return (
    <div aria-hidden="true" className={`dd-skeleton rounded-sm ${className}`} />
  );
}
