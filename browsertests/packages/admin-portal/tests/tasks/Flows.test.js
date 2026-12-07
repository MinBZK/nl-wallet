import { expect } from "@playwright/test"
import { USERS } from "../../data/users.js"
import { aTask, expectReviewActions, mockTaskLists, test } from "./helpers.js"

test.describe("Admin portal tasks", () => {
  test("The create-task wizard requires a reason and shows an overview", async ({
    adminPortal,
    accessibilityCheck,
    blockedRecoveryCode,
  }) => {
    await adminPortal.openAs(USERS.operator)

    await adminPortal.startCreateTask("Gebruiker deblokkeren")
    await adminPortal.addRecoveryCode(blockedRecoveryCode)
    await accessibilityCheck()

    await adminPortal.goToReasonStep()
    await expect(adminPortal.nextStepButton).toBeDisabled()
    await accessibilityCheck()

    await adminPortal.fillReasonAndGoToCheckStep("Browsertest")
    await expect(adminPortal.detailRow("Actie")).toContainText("Gebruiker(s) deblokkeren")
    await expect(adminPortal.detailRow("Reden")).toContainText("Browsertest")
    await accessibilityCheck()
  })

  test("A task can be created, is listed for its creator and can be withdrawn", async ({
    page,
    adminPortal,
    accessibilityCheck,
    operatorApi,
    blockedRecoveryCode,
  }) => {
    await adminPortal.openAs(USERS.operator)

    let taskId

    await test.step("The wizard creates the task", async () => {
      taskId = await adminPortal.createUnblockUserTask(blockedRecoveryCode, "Browsertest")
      operatorApi.withdrawAfterTest(taskId)
      await accessibilityCheck()
    })

    await test.step("The task is in 'my open tasks', not in 'open tasks' or the history", async () => {
      await adminPortal.showTaskList(adminPortal.navOpenTasks)
      await expect(adminPortal.taskRow(taskId)).toBeHidden()

      await adminPortal.showTaskList(adminPortal.navHistory)
      await expect(adminPortal.taskRow(taskId)).toBeHidden()

      await adminPortal.showTaskList(adminPortal.navMyTasks)
      await expect(adminPortal.taskRow(taskId)).toBeVisible()
    })

    await test.step("The details show the generic data and only let the creator withdraw", async () => {
      await adminPortal.openTaskDetails(taskId)
      await expect(adminPortal.detailRow("Actie")).toContainText("Gebruiker(s) deblokkeren")
      await expect(adminPortal.detailRow("Aangemaakt door:")).toContainText(`${USERS.operator.displayName} (jij)`)
      await expect(adminPortal.detailRow("Aangemaakt op:")).toContainText(/\d{2}-\d{2}-\d{4}.*\d{2}:\d{2}/)
      await expect(adminPortal.detailRow("Reden")).toContainText("Browsertest")
      await expect(adminPortal.withdrawButton).toBeVisible()
      await expect(adminPortal.approveButton).toBeHidden()
      await expect(adminPortal.rejectButton).toBeHidden()
      await accessibilityCheck()
    })

    await test.step("A withdrawn task moves to the history and has no actions left", async () => {
      await adminPortal.withdrawTask("Browsertest opruimen")

      // Withdrawing navigates back to the list, which reloads it.
      await expect(page).toHaveURL(/\/my-tasks$/)
      await adminPortal.tasksTable.waitFor()
      await expect(adminPortal.taskRow(taskId)).toBeHidden()

      await adminPortal.showTaskList(adminPortal.navHistory)
      await expect(adminPortal.taskRow(taskId)).toContainText("Ingetrokken")

      await adminPortal.openTaskDetails(taskId)
      await expect(adminPortal.detailRow("Reden")).toContainText("Browsertest")
      await expectReviewActions(adminPortal, { visible: false })
    })
  })

  // The open lists sort by creation date and the history by completion (e.g. withdrawnAt) date.
  for (const [listName, navLink, view, status, sortDate] of [
    ["open tasks", (portal) => portal.navOpenTasks, "reviewable", "created", "createdAt"],
    ["my open tasks", (portal) => portal.navMyTasks, "open", "created", "createdAt"],
    ["task history", (portal) => portal.navHistory, "history", "withdrawn", "withdrawnAt"],
  ]) {
    test(`The ${listName} list shows the newest tasks first`, async ({ page, adminPortal, accessibilityCheck }) => {
      const tasks = [
        aTask({ taskId: "01a19bb9-0000-7000-8000-000000000002", status, [sortDate]: "2026-01-16T10:00:00Z" }),
        aTask({ taskId: "01a19bb9-0000-7000-8000-000000000001", status, [sortDate]: "2026-01-15T10:00:00Z" }),
        aTask({ taskId: "01a19bb9-0000-7000-8000-000000000003", status, [sortDate]: "2026-01-17T10:00:00Z" }),
      ]
      await mockTaskLists(page, { [view]: tasks })
      await adminPortal.openAs(USERS.operator)

      await navLink(adminPortal).click()

      await expect(adminPortal.taskRows).toContainText([
        "01a19bb9-0000-7000-8000-000000000003",
        "01a19bb9-0000-7000-8000-000000000002",
        "01a19bb9-0000-7000-8000-000000000001",
      ])
      await accessibilityCheck()
    })
  }

  // TODO PVW-6444: enable once the backend answers 404 instead of 403 for a task the user may not see
  test.skip('A task that the user may not see shows "not found", without revealing that it exists', async ({
    teamleadSession,
    accessibilityCheck,
    operatorTask,
  }) => {
    await teamleadSession.openAs(USERS.teamlead)
    const response = await teamleadSession.openTaskByUrl(operatorTask.taskId)

    expect(response.status()).toBe(404)
    await expect(teamleadSession.taskNotFoundMessage).toBeVisible()
    await expectReviewActions(teamleadSession, { visible: false })
    await accessibilityCheck(teamleadSession.page)
  })

  test('A task that does not exist shows "not found"', async ({ adminPortal }) => {
    await adminPortal.openAs(USERS.operator)
    const response = await adminPortal.openTaskByUrl(crypto.randomUUID())

    expect(response.status()).toBe(404)
    await expect(adminPortal.taskNotFoundMessage).toBeVisible()
    await expectReviewActions(adminPortal, { visible: false })
  })
})
