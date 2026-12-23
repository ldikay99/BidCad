/** Sends one value at a time, always the last one given: a pointer moves more often than the engine draws. */
export class Latest<T> {
  readonly #send: (value: T) => Promise<unknown>;
  #next: { value: T } | null = null;
  #running: Promise<void> | null = null;

  constructor(send: (value: T) => Promise<unknown>) {
    this.#send = send;
  }

  get busy(): boolean {
    return this.#running !== null;
  }

  /** Resolves when nothing is left to send. */
  push(value: T): Promise<void> {
    this.#next = { value };
    this.#running ??= this.#run();
    return this.#running;
  }

  async #run(): Promise<void> {
    while (this.#next !== null) {
      const { value } = this.#next;
      this.#next = null;
      await this.#send(value).catch(() => undefined);
    }
    this.#running = null;
  }
}
