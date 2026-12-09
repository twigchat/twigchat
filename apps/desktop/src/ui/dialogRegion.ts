import { type InjectionKey, type Ref } from 'vue'

export interface DialogRegion {
  target: Readonly<Ref<HTMLElement | null>>
  openDialogs: Ref<number>
}

export const dialogRegionKey: InjectionKey<DialogRegion> = Symbol('workspace dialogs')
