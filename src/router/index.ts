import { createRouter, createWebHistory, type RouteRecordRaw } from 'vue-router'
import { isDemoHiddenRoute } from '@/demo/demoMode'
import { installLeaveCheck } from '@/utils/leaveCheck'
import { installMainScrollRestoration } from '@/utils/mainScrollRestoration'

const routes: RouteRecordRaw[] = [
  {
    path: '/',
    name: 'Home',
    component: () => import('@/pages/PageHome.vue'),
  },
  {
    path: '/media',
    alias: '/meta',
    name: 'Items',
    component: () => import('@/pages/PageItems.vue'),
  },
  {
    path: '/playlists',
    name: 'Playlists',
    component: () => import('@/pages/PagePlaylists.vue'),
  },
  {
    path: '/folders',
    name: 'Folders',
    component: () => import('@/pages/PageFolders.vue'),
  },
  {
    path: '/galleries',
    name: 'Galleries',
    component: () => import('@/pages/PageGalleries.vue'),
  },
  {
    path: '/markers',
    name: 'Markers',
    component: () => import('@/pages/PageMarkers.vue'),
  },
  {
    path: '/tags',
    name: 'AllTags',
    component: () => import('@/pages/PageAllTags.vue'),
  },
  {
    path: '/tag',
    name: 'Tag',
    component: () => import('@/pages/PageTag.vue'),
  },
  {
    path: '/settings',
    name: 'Settings',
    component: () => import('@/pages/PageSettings.vue'),
  },
  {
    // Phase 1 Drive spike — hidden dev route (not in nav).
    path: '/drive-spike',
    name: 'DriveSpike',
    component: () => import('@/pages/PageDriveSpike.vue'),
  },
]

const router = createRouter({
  history: createWebHistory(),
  routes,
})

router.beforeEach((to) => (isDemoHiddenRoute(to.path) ? {path: '/'} : true))
installLeaveCheck(router)
installMainScrollRestoration(router)

export default router
