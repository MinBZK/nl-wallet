import { USERS } from "../../../data/users.js"

export const UNKNOWN_RECOVERY_CODE = "browsertest-unknown-recovery-code"
export const ALLOWED_RECOVERY_CODE = "browsertest-allowed-recovery-code"

/** Mocks the recovery code lookup with the given `{ recoveryCode: response }` pairs. */
export async function mockRecoveryCodes(page, responses) {
  await page.route("**/admin-portal/recovery-codes/check", (route) =>
    route.fulfill({ json: responses[route.request().postDataJSON().recoveryCode] }),
  )
}

export async function openAndStartBlockUserTask(adminPortal) {
  await adminPortal.openAs(USERS.operator)
  await adminPortal.startCreateTask("Gebruiker blokkeren")
}
