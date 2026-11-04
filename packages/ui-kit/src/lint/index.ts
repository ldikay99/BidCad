/** Test-time helpers (Node): the source scanner for the no-native-controls rule (R-40). */
export {
  blankComments,
  formatViolations,
  NATIVE_INPUT_TYPES,
  type NativeControlViolation,
  type NativeRule,
  scanSourceForNativeControls,
} from "./nativeControls.ts";
export {
  assertNoNativeControlsInSources,
  findNativeControlViolations,
  type ScanOptions,
} from "./scanDirectory.ts";
