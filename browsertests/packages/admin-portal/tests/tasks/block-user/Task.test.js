import { expect } from "@playwright/test"
import { USERS } from "../../../data/users.js"
import { test } from "../helpers.js"
import {
  ALLOWED_RECOVERY_CODE,
  UNKNOWN_RECOVERY_CODE,
  mockRecoveryCodes,
  openAndStartBlockUserTask,
} from "./helpers.js"

test.describe("Admin portal tasks", () => {
  test.describe("Block user", () => {
    test("A user with an unknown recovery code can be blocked: the task is created and listed", async ({
      adminPortal,
      accessibilityCheck,
    }) => {
      await openAndStartBlockUserTask(adminPortal)

      await adminPortal.searchRecoveryCode(UNKNOWN_RECOVERY_CODE)
      await expect(adminPortal.userSearchResult).toContainText("Status: Gebruiker is niet gevonden")
      await accessibilityCheck()

      await adminPortal.chooseUserButton(UNKNOWN_RECOVERY_CODE).click()
      await expect(adminPortal.removeUserButton(UNKNOWN_RECOVERY_CODE)).toBeVisible()
      await adminPortal.goToReasonStep()
      await adminPortal.fillReasonAndGoToCheckStep("Browsertest")

      await expect(adminPortal.detailRow("Actie")).toContainText("Gebruiker(s) blokkeren")
      await expect(adminPortal.detailRow("Doel:")).toContainText("1 gebruiker")
      await expect(adminPortal.detailRowItems("Herstelcodes")).toHaveText([UNKNOWN_RECOVERY_CODE])
      await accessibilityCheck()

      await adminPortal.submitTask()
      const taskId = await adminPortal.createdTaskId()

      await adminPortal.showTaskList(adminPortal.navMyTasks)
      await adminPortal.openTaskDetails(taskId)
      await expect(adminPortal.detailRow("Actie")).toContainText("Gebruiker(s) blokkeren")
      await expect(adminPortal.detailRowItems("Herstelcodes")).toHaveText([UNKNOWN_RECOVERY_CODE])
    })

    test("HTML in a recovery code is shown as text in the wizard and in the details from the backend", async ({
      page,
      adminPortal,
    }) => {
      const htmlCode = '<img src="x" onerror="window.xssExecuted = true">'
      await openAndStartBlockUserTask(adminPortal)

      await adminPortal.searchRecoveryCode(htmlCode)
      await expect(adminPortal.userSearchResult).toContainText(htmlCode)

      await adminPortal.chooseUserButton(htmlCode).click()
      await adminPortal.goToReasonStep()
      await adminPortal.fillReasonAndGoToCheckStep("Browsertest")
      await expect(adminPortal.detailRowItems("Herstelcodes")).toHaveText([htmlCode])
      await adminPortal.submitTask()
      const taskId = await adminPortal.createdTaskId()

      await adminPortal.showTaskList(adminPortal.navMyTasks)
      await adminPortal.openTaskDetails(taskId)
      await expect(adminPortal.detailRowItems("Herstelcodes")).toHaveText([htmlCode])
      expect(await page.evaluate(() => globalThis.xssExecuted)).toBeUndefined()
    })

    test("A found user shows its status and wallet counts (mocked lookup)", async ({
      page,
      adminPortal,
      accessibilityCheck,
    }) => {
      await mockRecoveryCodes(page, {
        [ALLOWED_RECOVERY_CODE]: { status: "allowed", revokableWalletCount: 2, revokedWalletCount: 1 },
      })
      await openAndStartBlockUserTask(adminPortal)

      await adminPortal.searchRecoveryCode(ALLOWED_RECOVERY_CODE)
      await expect(adminPortal.userSearchResult).toContainText("Status: Gebruiker kan worden geblokkeerd")
      await expect(adminPortal.userSearchResult).toContainText("Nog in te trekken wallets: 2")
      await expect(adminPortal.userSearchResult).toContainText("Al ingetrokken wallets: 1")
      await expect(adminPortal.userSearchResult).toContainText("Totaal aantal wallets: 3")
      await expect(adminPortal.chooseUserButton(ALLOWED_RECOVERY_CODE)).toBeVisible()
      await accessibilityCheck()
    })

    test("A user on the block list shows the blocked status and cannot be chosen", async ({
      adminPortal,
      blockedRecoveryCode,
      accessibilityCheck,
    }) => {
      await openAndStartBlockUserTask(adminPortal)

      await adminPortal.searchRecoveryCode(blockedRecoveryCode)
      await expect(adminPortal.userSearchResult).toContainText("Status: Gebruiker is al geblokkeerd")
      await expect(adminPortal.chooseUserButton(blockedRecoveryCode)).toBeHidden()
      await accessibilityCheck()
    })

    test("A reviewer sees the action and all recovery codes of a block user task created by someone else", async ({
      adminPortal,
      creatorApi,
      accessibilityCheck,
    }) => {
      const recoveryCodes = [`browsertest-${crypto.randomUUID()}`, `browsertest-${crypto.randomUUID()}`]
      const task = await creatorApi.createTask("block_user", { recoveryCodes }, "Browsertest")
      await adminPortal.openAs(USERS.operator)

      await adminPortal.openReviewableTask(task.taskId)

      await expect(adminPortal.detailRow("Actie")).toContainText("Gebruiker(s) blokkeren")
      await expect(adminPortal.detailRow("Doel:")).toHaveText(/^Doel:\s*2 gebruikers$/)
      await expect(adminPortal.detailRowItems("Herstelcodes")).toHaveText(recoveryCodes)
      await accessibilityCheck()
    })
  })
})
