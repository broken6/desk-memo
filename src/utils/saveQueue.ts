import type { AppData } from "../types/todo";

export interface Snapshot {
  revision: number;
  data: AppData;
}

export interface SaveResult {
  applied: boolean;
  snapshot: Snapshot;
}

export type Edit = (data: AppData) => AppData;

interface View {
  data: AppData;
  pending: number;
  error: string | null;
}

/** Replays pure edits on the latest committed document; only one save is in flight. */
export class SaveQueue {
  private snapshot: Snapshot | undefined;
  private edits: Edit[] = [];
  private saving = false;
  private error: string | null = null;

  constructor(
    private readonly save: (revision: number, data: AppData) => Promise<SaveResult>,
    private readonly publish: (view: View) => void,
  ) {}

  private remember(snapshot: Snapshot) {
    if (!this.snapshot || snapshot.revision >= this.snapshot.revision) {
      this.snapshot = snapshot;
    }
  }

  private notify() {
    if (!this.snapshot) return;
    this.publish({
      data: this.edits.reduce((data, edit) => edit(data), this.snapshot.data),
      pending: this.edits.length,
      error: this.error,
    });
  }

  accept(snapshot: Snapshot) {
    this.remember(snapshot);
    // A refresh may include the in-flight edit whose acknowledgement has not arrived.
    // Do not replay that edit on top of the refresh until its result is known.
    if (!this.saving) this.notify();
  }

  enqueue(edit: Edit) {
    if (!this.snapshot) return;
    this.edits.push(edit);
    if (!this.saving) this.notify();
    void this.flush();
  }

  retry() {
    this.error = null;
    this.notify();
    void this.flush();
  }

  private async flush() {
    if (this.saving || this.error || !this.snapshot || !this.edits.length) return;
    this.saving = true;
    // Keep fresh snapshots separate while a save is in flight, so optimistic
    // edits are never applied twice to a refresh containing an unacknowledged edit.
    let shown = this.snapshot;
    let conflicts = 0;
    const publish = () => this.publish({
      data: this.edits.reduce((data, edit) => edit(data), shown.data),
      pending: this.edits.length,
      error: this.error,
    });
    try {
      while (this.edits.length) {
        const batch = this.edits.slice();
        publish();
        const next = batch.reduce((data, edit) => edit(data), shown.data);
        const result = await this.save(shown.revision, next);
        this.remember(result.snapshot);
        if (result.applied) {
          this.edits.splice(0, batch.length);
          conflicts = 0;
        } else if (++conflicts >= 8) {
          throw new Error("数据正在变更，请重试");
        }
        shown = this.snapshot;
      }
    } catch (error) {
      this.error = String(error);
    } finally {
      this.saving = false;
      this.notify();
    }
  }
}
