/**
 * Something looked up once per repo (or other key) and kept: a repo's remotes, its pull request comments
 * setting, its icon. One lookup per key at a time, shared by everyone who asks.
 *
 * - `get(key)`: the answer, waiting for it if need be.
 * - `known(key)`: the answer so far, at once (undefined until there's been one, and it's then asked for). It's
 *   reactive, so what shows it updates when it comes, or changes. It's safe in a `$derived` or a template:
 *   starting a lookup changes no state there and then, only when the answer comes.
 * - `refresh(key)`: look again (after the thing changed), keeping the old answer meanwhile.
 * - `set(key, value)`: an answer known some other way (just saved by the app).
 *
 * An answer that arrives after a newer lookup for its key has started is dropped, so a slow old read can't
 * overwrite a new one. A lookup that fails gives `fallback` and is kept, as an answer; with no fallback it's
 * forgotten, so the next `known` asks again.
 */
export class RepoMemo<T> {
  private reads = new Map<string, { token: number; answer: Promise<T> }>();
  private token = 0;
  private values = $state.raw<Record<string, T>>({});

  constructor(
    private lookUp: (key: string) => Promise<T>,
    private options: { fallback?: T } = {},
  ) {}

  get(key: string): Promise<T> {
    return this.reads.get(key)?.answer ?? this.read(key);
  }

  /** Whether it's been asked for (and not forgotten since). */
  has(key: string): boolean {
    return this.reads.has(key);
  }

  known(key: string): T | undefined {
    if (!this.reads.has(key)) this.read(key);
    return this.values[key];
  }

  /** Look again. True if the answer differs from the last one. */
  async refresh(key: string): Promise<boolean> {
    const before = this.values[key];
    const now = await this.read(key);
    return !same(before, now);
  }

  set(key: string, value: T) {
    this.reads.set(key, { token: ++this.token, answer: Promise.resolve(value) });
    this.store(key, value);
  }

  /** Forget a key (a repo removed from the list): the next ask looks it up again. */
  forget(key: string) {
    this.reads.delete(key);
    if (key in this.values) {
      const { [key]: _, ...rest } = this.values;
      this.values = rest;
    }
  }

  private read(key: string): Promise<T> {
    const token = ++this.token;
    const latest = () => this.reads.get(key)?.token === token;
    const answer = this.lookUp(key).then(
      (value) => {
        if (latest()) this.store(key, value);
        return value;
      },
      (e) => {
        if ("fallback" in this.options) {
          const value = this.options.fallback as T;
          if (latest()) this.store(key, value);
          return value;
        }
        if (latest()) this.reads.delete(key);
        throw e;
      },
    );
    this.reads.set(key, { token, answer });
    return answer;
  }

  /** Keep an answer, telling what shows it only if it changed. */
  private store(key: string, value: T) {
    if (key in this.values && same(this.values[key], value)) return;
    this.values = { ...this.values, [key]: value };
  }
}

const same = (a: unknown, b: unknown) => a === b || JSON.stringify(a) === JSON.stringify(b);
