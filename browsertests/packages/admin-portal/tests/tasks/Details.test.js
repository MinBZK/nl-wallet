import { expect } from "@playwright/test"
import { CREATOR, USERS } from "../../data/users.js"
import { expectReviewActions, openTaskToReview, test } from "./helpers.js"

test.describe("Admin portal tasks", () => {
  test.describe("A task of the logged in user", () => {
    test("Withdrawing requires a reason, calls the API and returns to the list", async ({
      page,
      adminPortal,
      accessibilityCheck,
      operatorTask,
    }) => {
      const withdrawUrl = `**/admin-portal/tasks/${operatorTask.taskId}/withdraw`
      await adminPortal.openAs(USERS.operator)
      await adminPortal.navMyTasks.click()
      await adminPortal.openTaskDetails(operatorTask.taskId)

      await adminPortal.withdrawButton.click()
      await expect(adminPortal.confirmWithdrawButton).toBeDisabled()
      await accessibilityCheck()

      await adminPortal.reasonInput.fill("Niet meer nodig")
      const withdrawRequest = page.waitForRequest(withdrawUrl)
      await adminPortal.confirmWithdrawButton.click()

      expect((await withdrawRequest).postDataJSON()).toEqual({ withdrawalComment: "Niet meer nodig" })
      await expect(page).toHaveURL(/\/my-tasks$/)
    })
  })

  test.describe("Reviewing a task of another user", () => {
    test("It is listed in 'open tasks' and the details offer review but not withdrawal", async ({
      adminPortal,
      accessibilityCheck,
      reviewableTask,
    }) => {
      await adminPortal.openAs(USERS.operator)

      await expect(adminPortal.taskRow(reviewableTask.taskId)).toContainText(CREATOR.displayName)
      await adminPortal.openReviewableTask(reviewableTask.taskId)

      await expect(adminPortal.detailRow("Aangemaakt door:")).toContainText(CREATOR.displayName)
      await expect(adminPortal.detailRow("Reden")).toContainText(reviewableTask.taskReason)
      await expectReviewActions(adminPortal, { visible: true })
      await accessibilityCheck()
    })

    test("Approving executes the task and moves it to the history", async ({
      page,
      adminPortal,
      accessibilityCheck,
      reviewableTask,
    }) => {
      const reviewUrl = await openTaskToReview(adminPortal, reviewableTask)

      await adminPortal.approveButton.click()
      await expect(adminPortal.confirmApproveButton).toBeVisible()
      await accessibilityCheck()
      const reviewRequest = page.waitForRequest(reviewUrl)
      await adminPortal.confirmApproveButton.click()

      expect((await reviewRequest).postDataJSON()).toEqual({ verdict: "approve", reviewComment: "" })
      await expect(page).toHaveURL(/\/tasks$/)

      await adminPortal.showTaskList(adminPortal.navHistory)
      await expect(adminPortal.taskRow(reviewableTask.taskId)).toContainText("Goedgekeurd")
      await expect(adminPortal.taskRow(reviewableTask.taskId)).toContainText("Succesvol")
    })

    test("Rejecting requires a reason and moves the task to the history", async ({
      page,
      adminPortal,
      accessibilityCheck,
      reviewableTask,
    }) => {
      const reviewUrl = await openTaskToReview(adminPortal, reviewableTask)

      await adminPortal.rejectButton.click()
      await expect(adminPortal.confirmRejectButton).toBeDisabled()
      await accessibilityCheck()

      await adminPortal.reasonInput.fill("Niet nodig")
      const reviewRequest = page.waitForRequest(reviewUrl)
      await adminPortal.confirmRejectButton.click()

      expect((await reviewRequest).postDataJSON()).toEqual({ verdict: "reject", reviewComment: "Niet nodig" })
      await expect(page).toHaveURL(/\/tasks$/)

      await adminPortal.showTaskList(adminPortal.navHistory)
      await expect(adminPortal.taskRow(reviewableTask.taskId)).toContainText("Afgewezen")
    })

    for (const [status, verdict, aCompletedTask] of [
      [
        "approved",
        "Goedgekeurd",
        async ({ operatorApi, creatorApi }, recoveryCode) => {
          const task = await creatorApi.createUnblockUserTask(recoveryCode, "Browsertest")
          return operatorApi.review(task.taskId, "approve")
        },
      ],
      [
        "rejected",
        "Afgewezen",
        async ({ operatorApi, creatorApi }, recoveryCode) => {
          const task = await creatorApi.createUnblockUserTask(recoveryCode, "Browsertest")
          return operatorApi.review(task.taskId, "reject", "Opmerking")
        },
      ],
      [
        "withdrawn",
        "Ingetrokken",
        async ({ operatorApi }, recoveryCode) => {
          const task = await operatorApi.createUnblockUserTask(recoveryCode, "Browsertest")
          return operatorApi.withdraw(task.taskId, "Opmerking")
        },
      ],
    ]) {
      test(`A task with status ${status} is in the history and can no longer be reviewed`, async ({
        adminPortal,
        accessibilityCheck,
        operatorApi,
        creatorApi,
        blockedRecoveryCode,
      }) => {
        const task = await aCompletedTask({ operatorApi, creatorApi }, blockedRecoveryCode)
        await adminPortal.openAs(USERS.operator)

        await adminPortal.showTaskList(adminPortal.navHistory)
        await expect(adminPortal.taskRow(task.taskId)).toContainText(verdict)
        await accessibilityCheck()
        await adminPortal.openTaskDetails(task.taskId)

        await expect(adminPortal.detailRow("Reden")).toContainText(task.taskReason)
        await expectReviewActions(adminPortal, { visible: false })
        await accessibilityCheck()
      })
    }
  })
})
