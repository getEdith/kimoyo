import data from "../data/benchmarks.json";

export interface Task {
  area: string;
  task: string;
  median_ms: number;
  peak_mb: number;
}

export const benchmarks = data;

export function findTask(name: string): Task | undefined {
  return data.tasks.find((task) => task.task === name);
}

export interface Platform {
  name: string;
  bytes: number;
  download_bytes?: number;
}

export const platforms: Platform[] = data.binary.platforms;
export const primaryPlatform = platforms[0];
export const smallestBytes = Math.min(...platforms.map((platform) => platform.bytes));
export const largestBytes = Math.max(...platforms.map((platform) => platform.bytes));

export const areas: string[] = [...new Set(data.tasks.map((task) => task.area))];
