// Pieces of a picture that are loaded on demand and kept while there is room.
import { useSyncExternalStore } from "react";
import { messageOf } from "../engine-instance";
import { SupersededError } from "../engine/types";

export interface Tile<T> {
  key: string;
  load: () => Promise<T>;
}

export class TileCache<T> {
  private ready = new Map<string, T>();
  private failed = new Map<string, string>();
  private loading = new Set<string>();
  private waiting: Tile<T>[] = [];
  private listeners = new Set<() => void>();
  private count = 0;

  constructor(
    private capacity: number,
    private parallel = 2,
  ) {}

  /** The tile if it is loaded. */
  get(key: string): T | undefined {
    const value = this.ready.get(key);
    if (value !== undefined) {
      this.ready.delete(key);
      this.ready.set(key, value);
    }
    return value;
  }

  /** Why the tile could not be loaded. */
  error = (key: string): string | null => this.failed.get(key) ?? null;

  /** Load these, most urgent first. Tiles that were asked for before and have not started are dropped. */
  want(tiles: Tile<T>[]): void {
    const unique = new Map(tiles.map((t) => [t.key, t]));
    this.waiting = [...unique.values()].filter((t) => !this.ready.has(t.key) && !this.loading.has(t.key) && !this.failed.has(t.key));
    this.next();
  }

  private next(): void {
    while (this.loading.size < this.parallel) {
      const tile = this.waiting.shift();
      if (!tile) return;
      this.loading.add(tile.key);
      tile
        .load()
        .then((value) => {
          this.ready.set(tile.key, value);
          for (const old of this.ready.keys()) {
            if (this.ready.size <= this.capacity) break;
            this.ready.delete(old);
          }
        })
        .catch((e) => {
          if (!(e instanceof SupersededError)) this.failed.set(tile.key, messageOf(e));
        })
        .finally(() => {
          this.loading.delete(tile.key);
          this.count++;
          this.next();
          for (const f of [...this.listeners]) f();
        });
    }
  }

  private subscribe = (f: () => void) => {
    this.listeners.add(f);
    return () => this.listeners.delete(f);
  };
  private version = () => this.count;

  /** Re-renders the component when a tile arrives; use the value as a dependency of the drawing. */
  useVersion = (): number => useSyncExternalStore(this.subscribe, this.version);
}
