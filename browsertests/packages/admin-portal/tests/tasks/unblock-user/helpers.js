import { USERS } from "../../../data/users.js"

export const NOT_BLOCKED_RECOVERY_CODE = "browsertest-not-blocked-recovery-code"

export const NOT_FOUND_MESSAGE = "Gebruiker is niet gevonden. Controleer de herstelcode. Probeer het daarna opnieuw."

export async function openAndStartUnblockUserTask(adminPortal) {
  await adminPortal.openAs(USERS.operator)
  await adminPortal.startCreateTask("Gebruiker deblokkeren")
}
