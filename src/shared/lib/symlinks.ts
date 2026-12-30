import { symlinkOverviewSchema, type SymlinkOverview } from '@/shared/schemas'
import { invokeCmd } from './tauri'

export const getSymlinkOverview = async (): Promise<SymlinkOverview> =>
  symlinkOverviewSchema.parse(await invokeCmd<unknown>('get_symlink_overview'))
