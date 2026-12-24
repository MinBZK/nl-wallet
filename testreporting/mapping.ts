import { basename, extname } from "node:path"

// Mapping to rename filenames to human-readable strings
const filenameToGroupMapping: Record<string, string> = {
  "browsertest-wallet-web": "Browsertests",
  "browsertest-fallback-pages": "Browsertests",
  "browsertest-revocation-portal": "Browsertests",
  "browsertest-admin-portal": "Browsertests",
  "e2e-android": "End-to-end tests (Android)",
  "e2e-ios": "End-to-end tests (iOS)",
  flutter: "Wallet App",
  "flutter-ui": "Golden Tests",
  web: "Wallet Web",
  "ios-device": "Platform Support iOS",
  "wallet-ios-device": "Wallet iOS",
  android: "Platform Support Android",
  "android-device": "Platform Support Android",
  rust: "Wallet Core",
  "revocation-portal": "Revocation Portal",
  "admin-portal": "Admin Portal",
}

export function fileNameToGroup(fileName: string) {
  return filenameToGroupMapping[basename(fileName, extname(fileName))] || fileName
}
