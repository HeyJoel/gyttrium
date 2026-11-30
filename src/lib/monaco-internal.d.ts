// Minimal types for the Monaco internals we reach into (not in its public d.ts).
declare module "monaco-editor/base/common/errors.js" {
  export const errorHandler: { unexpectedErrorHandler: (e: unknown) => void };
  export function isCancellationError(e: unknown): boolean;
}
