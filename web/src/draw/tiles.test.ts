import { expect, test } from "bun:test";
import { SupersededError } from "../engine/types";
import { TileCache } from "./tiles";

const settle = () => new Promise((r) => setTimeout(r, 5));

test("a tile that is wanted twice is loaded once", async () => {
  const cache = new TileCache<string>(10);
  let loads = 0;
  const tile = { key: "a", load: async () => `${++loads}` };
  cache.want([tile, tile]);
  await settle();
  expect(cache.get("a")).toBe("1");
});

test("tiles that have not started are dropped when others are wanted", async () => {
  const cache = new TileCache<string>(10, 1);
  const loaded: string[] = [];
  const tile = (key: string) => ({ key, load: async () => (loaded.push(key), key) });
  cache.want([tile("a"), tile("b")]);
  cache.want([tile("c")]);
  await settle();
  expect(loaded).toEqual(["a", "c"]);
});

test("a failure is kept with its reason; a superseded load is tried again", async () => {
  const cache = new TileCache<string>(10);
  let first = true;
  const again = {
    key: "b",
    load: async () => {
      if (!first) return "b";
      first = false;
      throw new SupersededError();
    },
  };
  cache.want([{ key: "a", load: () => Promise.reject(new Error("Too short")) }, again]);
  await settle();
  expect(cache.error("a")).toBe("Too short");
  expect(cache.error("b")).toBeNull();
  cache.want([again]);
  await settle();
  expect(cache.get("b")).toBe("b");
});

test("the tiles used longest ago make room", async () => {
  const cache = new TileCache<string>(2);
  const tile = (key: string) => ({ key, load: async () => key });
  cache.want([tile("a"), tile("b")]);
  await settle();
  cache.get("a");
  cache.want([tile("c")]);
  await settle();
  expect([cache.get("a"), cache.get("b"), cache.get("c")]).toEqual(["a", undefined, "c"]);
});
