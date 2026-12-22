import type { RouteRecordRaw } from 'vue-router'
import OpenTasksView from '@/views/OpenTasksView.vue'
import ErrorView from '@/views/ErrorView.vue'
import ForbiddenView from '@/views/ForbiddenView.vue'
import LoginView from '@/views/LoginView.vue'
import MyOpenTasksView from '@/views/MyOpenTasksView.vue'
import TaskHistoryView from '@/views/TaskHistoryView.vue'
import CreateTaskView from '@/views/CreateTaskView.vue'
import TaskDetailsView from '@/views/TaskDetailsView.vue'
import LoadingState from '@/components/LoadingState.vue'
import taskListIcon from '@/assets/icons/task-list.svg'
import accountIcon from '@/assets/icons/account.svg'
import activityIcon from '@/assets/icons/activity.svg'
import type { UserProfile } from '@/composables/authentication.ts'
import { Privilege } from '@/types/privilege.ts'

declare module 'vue-router' {
  interface RouteMeta {
    title: string
    description: string
    fullscreen?: boolean
    /** Omits the page header (title and description) for views that carry their own. */
    hideHeader?: boolean
    /** When supplied it shows the route in the sidebar, in declaration order. */
    navItem?: { icon: string; title?: string }
    /** Restricts the route to matching users; omitted means every authenticated user. */
    canAccess?: (user: UserProfile) => boolean
  }
}

export const routes: RouteRecordRaw[] = [
  {
    // Never rendered: the global guard below redirects it to the first accessible sidebar route.
    path: '/',
    name: 'home',
    component: LoadingState,
  },
  {
    path: '/forbidden',
    name: 'forbidden',
    component: ForbiddenView,
    meta: {
      title: 'Geen toegang',
      description: 'Je hebt geen rechten om deze pagina te bekijken.',
      hideHeader: true,
    },
  },
  {
    path: '/error',
    name: 'error',
    component: ErrorView,
    meta: { fullscreen: true, title: '', description: '' },
  },
  {
    path: '/login',
    name: 'login',
    component: LoginView,
    meta: { fullscreen: true, title: '', description: '' },
  },
  {
    path: '/all-tasks',
    name: 'all-open-tasks',
    component: OpenTasksView,
    props: { view: 'all_open' },
    meta: {
      title: 'Alle openstaande taken',
      description:
        'Je ziet alle taken binnen je team die nog beoordeeld moeten worden. Je kunt ze zelf niet beoordelen.',
      navItem: { icon: taskListIcon },
      canAccess: (user) => user.privileges.includes(Privilege.ShowAllTasks),
    },
  },
  {
    path: '/tasks',
    name: 'open-tasks',
    component: OpenTasksView,
    props: { view: 'reviewable' },
    meta: {
      title: 'Taken om te beoordelen',
      description:
        'Je ziet alleen taken die passen bij jouw rol en rechten. Dit zijn de taken waarvoor jij nu iets moet doen.',
      navItem: { icon: taskListIcon, title: 'Te beoordelen' },
      canAccess: (user) => user.canCreateTask,
    },
  },
  {
    path: '/my-tasks',
    name: 'my-open-tasks',
    component: MyOpenTasksView,
    meta: {
      title: 'Door mij aangemaakt',
      description:
        'Dit zijn jouw open taken. Een andere gebruiker met rechten moet deze taak uitvoeren.',
      navItem: { icon: accountIcon },
      canAccess: (user) => user.canCreateTask,
    },
  },
  {
    path: '/history',
    name: 'task-history',
    component: TaskHistoryView,
    meta: {
      title: 'Taakgeschiedenis',
      description: 'Bekijk gesloten taken en het oordeel.',
      navItem: { icon: activityIcon },
    },
  },
  {
    path: '/tasks/:id',
    name: 'task-details',
    component: TaskDetailsView,
    meta: {
      title: 'Taakdetails',
      description: 'Bekijk de details en kies wat je wilt doen.',
    },
  },
  {
    path: '/create-task/:type',
    name: 'create-task',
    component: CreateTaskView,
    meta: {
      title: 'Taak aanmaken',
      description: 'Je maakt de taak in 3 stappen aan.',
    },
  },
]
