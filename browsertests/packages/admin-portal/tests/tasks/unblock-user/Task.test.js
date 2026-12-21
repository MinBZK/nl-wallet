import { expect } from "@playwright/test"
import { USERS } from "../../../data/users.js"
import { test } from "../helpers.js"
import { NOT_BLOCKED_RECOVERY_CODE, NOT_FOUND_MESSAGE, openAndStartUnblockUserTask } from "./helpers.js"

test.describe("Admin portal tasks", () => {
  test.describe("Unblock user", () => {
    test("A user who is not on the block list is not found and cannot be chosen", async ({
      adminPortal,
      accessibilityCheck,
    }) => {
      await openAndStartUnblockUserTask(adminPortal)

      await adminPortal.searchRecoveryCode(NOT_BLOCKED_RECOVERY_CODE)

      await expect(adminPortal.recoveryCodeStepError).toHaveText(NOT_FOUND_MESSAGE)
      await expect(adminPortal.recoveryCodeSearchInput).toHaveAttribute("aria-invalid", "true")
      await expect(adminPortal.userSearchResult).toBeHidden()
      await accessibilityCheck()
    })

    test("A task for two blocked users is summarized and stored", async ({
      adminPortal,
      accessibilityCheck,
      blockedRecoveryCodes,
    }) => {
      const [firstCode, secondCode] = blockedRecoveryCodes
      await openAndStartUnblockUserTask(adminPortal)

      await adminPortal.searchRecoveryCode(firstCode)
      await expect(adminPortal.userSearchResult).toContainText("Status: Gebruiker is al geblokkeerd")
      await accessibilityCheck()
      await adminPortal.chooseUserButton(firstCode).click()
      await adminPortal.addRecoveryCode(secondCode)
      await expect(adminPortal.removeUserButton(firstCode)).toBeVisible()
      await expect(adminPortal.removeUserButton(secondCode)).toBeVisible()

      await adminPortal.goToReasonStep()
      await adminPortal.fillReasonAndGoToCheckStep("Browsertest")
      await expect(adminPortal.detailRow("Actie")).toContainText("Gebruiker(s) deblokkeren")
      await expect(adminPortal.detailRow("Doel:")).toHaveText(/^Doel:\s*2 gebruikers$/)
      await expect(adminPortal.detailRowItems("Herstelcodes")).toHaveText(blockedRecoveryCodes)
      await accessibilityCheck()

      await adminPortal.submitTask()
      const taskId = await adminPortal.createdTaskId()
      await expect(adminPortal.detailRow("Doel:")).toHaveText(/^Doel:\s*2 gebruikers$/)

      await adminPortal.showTaskList(adminPortal.navMyTasks)
      await adminPortal.openTaskDetails(taskId)
      await expect(adminPortal.detailRowItems("Herstelcodes")).toHaveText(blockedRecoveryCodes)
    })

    test("A reviewer sees the action and all recovery codes of a task created by someone else", async ({
      adminPortal,
      accessibilityCheck,
      creatorApi,
      blockedRecoveryCodes,
    }) => {
      const task = await creatorApi.createTask("unblock_user", { recoveryCodes: blockedRecoveryCodes }, "Browsertest")
      await adminPortal.openAs(USERS.operator)

      await adminPortal.openReviewableTask(task.taskId)

      await expect(adminPortal.detailRow("Actie")).toContainText("Gebruiker(s) deblokkeren")
      await expect(adminPortal.detailRow("Doel:")).toHaveText(/^Doel:\s*2 gebruikers$/)
      await expect(adminPortal.detailRowItems("Herstelcodes")).toHaveText(blockedRecoveryCodes)
      await accessibilityCheck()
    })

    test("Approving removes all users from the block list and shows a successful result", async ({
      adminPortal,
      accessibilityCheck,
      operatorApi,
      creatorApi,
      blockedRecoveryCodes,
    }) => {
      const task = await creatorApi.createTask("unblock_user", { recoveryCodes: blockedRecoveryCodes }, "Browsertest")
      await operatorApi.review(task.taskId, "approve")
      await adminPortal.openAs(USERS.operator)

      await adminPortal.showTaskList(adminPortal.navHistory)
      await expect(adminPortal.taskRow(task.taskId)).toContainText("Succesvol")
      await adminPortal.openTaskDetails(task.taskId)
      await expect(adminPortal.logEntry("Resultaat:")).toContainText(/Op:\s*\d{2}-\d{2}-\d{4}/)
      await expect(adminPortal.logEntry("Resultaat:")).toContainText("Succesvol")
      await accessibilityCheck()

      await openAndStartUnblockUserTask(adminPortal)
      for (const recoveryCode of blockedRecoveryCodes) {
        await adminPortal.searchRecoveryCode(recoveryCode)
        await expect(adminPortal.recoveryCodeStepError).toHaveText(NOT_FOUND_MESSAGE)
      }
    })

    test("A user stays on the block list when the task is rejected", async ({
      adminPortal,
      operatorApi,
      blockedRecoveryCode,
      reviewableTask,
    }) => {
      await operatorApi.review(reviewableTask.taskId, "reject", "Browsertest")

      await openAndStartUnblockUserTask(adminPortal)
      await adminPortal.searchRecoveryCode(blockedRecoveryCode)
      await expect(adminPortal.userSearchResult).toContainText("Status: Gebruiker is al geblokkeerd")
    })

    test("A user stays on the block list when the task is withdrawn", async ({
      adminPortal,
      operatorApi,
      blockedRecoveryCode,
      operatorTask,
    }) => {
      await operatorApi.withdraw(operatorTask.taskId, "Browsertest")

      await openAndStartUnblockUserTask(adminPortal)
      await adminPortal.searchRecoveryCode(blockedRecoveryCode)
      await expect(adminPortal.userSearchResult).toContainText("Status: Gebruiker is al geblokkeerd")
    })

    test("The backend refuses a task for a user who was unblocked after being chosen", async ({
      page,
      adminPortal,
      accessibilityCheck,
      operatorApi,
      creatorApi,
      blockedRecoveryCode,
    }) => {
      await openAndStartUnblockUserTask(adminPortal)
      await adminPortal.addRecoveryCode(blockedRecoveryCode)
      await adminPortal.goToReasonStep()
      await adminPortal.fillReasonAndGoToCheckStep("Browsertest")

      const otherTask = await creatorApi.createUnblockUserTask(blockedRecoveryCode, "Browsertest")
      await operatorApi.review(otherTask.taskId, "approve")
      const createResponse = page.waitForResponse(
        (response) => response.url().endsWith("/admin-portal/tasks") && response.request().method() === "POST",
      )
      await adminPortal.submitTask()

      expect((await createResponse).status()).toBe(404)
      await expect(adminPortal.retryButton).toBeVisible()
      await expect(adminPortal.taskCreatedHeading).toBeHidden()
      await accessibilityCheck()
    })
  })
})
