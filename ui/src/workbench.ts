// The VS Code workbench (monaco-vscode-api), wired to the VM:
// nixontab:// file system, terminals (guest ptys) in the panel, the agent on the left.
import { initialize } from '@codingame/monaco-vscode-api'
import { registerCustomProvider } from '@codingame/monaco-vscode-files-service-override'
import getWorkbench, { registerCustomView, ViewContainerLocation, Parts, setPartVisibility } from '@codingame/monaco-vscode-workbench-service-override'
import getQuickAccess from '@codingame/monaco-vscode-quickaccess-service-override'
import getLog from '@codingame/monaco-vscode-log-service-override'
import getExtensions from '@codingame/monaco-vscode-extensions-service-override'
import getModel from '@codingame/monaco-vscode-model-service-override'
import getNotifications from '@codingame/monaco-vscode-notifications-service-override'
import getKeybindings from '@codingame/monaco-vscode-keybindings-service-override'
import getTextmate from '@codingame/monaco-vscode-textmate-service-override'
import getTheme from '@codingame/monaco-vscode-theme-service-override'
import getLanguages from '@codingame/monaco-vscode-languages-service-override'
import getPreferences from '@codingame/monaco-vscode-preferences-service-override'
import getBanner from '@codingame/monaco-vscode-view-banner-service-override'
import getStatusBar from '@codingame/monaco-vscode-view-status-bar-service-override'
import getTitleBar from '@codingame/monaco-vscode-view-title-bar-service-override'
import getOutput from '@codingame/monaco-vscode-output-service-override'
import getTerminal from '@codingame/monaco-vscode-terminal-service-override'
import getAccessibility from '@codingame/monaco-vscode-accessibility-service-override'
import getStorage from '@codingame/monaco-vscode-storage-service-override'
import getLifecycle from '@codingame/monaco-vscode-lifecycle-service-override'
import getEnvironment from '@codingame/monaco-vscode-environment-service-override'
import getWorkspaceTrust from '@codingame/monaco-vscode-workspace-trust-service-override'
import getWorkingCopy from '@codingame/monaco-vscode-working-copy-service-override'
import getExplorer from '@codingame/monaco-vscode-explorer-service-override'
import getOutline from '@codingame/monaco-vscode-outline-service-override'
import getSnippets from '@codingame/monaco-vscode-snippets-service-override'
import getSearch from '@codingame/monaco-vscode-search-service-override'
import getDialogs from '@codingame/monaco-vscode-dialogs-service-override'
import getConfiguration from '@codingame/monaco-vscode-configuration-service-override'
import getMarkers from '@codingame/monaco-vscode-markers-service-override'
import getBulkEdit from '@codingame/monaco-vscode-bulk-edit-service-override'
import '@codingame/monaco-vscode-theme-defaults-default-extension'
import '@codingame/monaco-vscode-json-default-extension'
import '@codingame/monaco-vscode-markdown-basics-default-extension'
import '@codingame/monaco-vscode-shellscript-default-extension'
import '@codingame/monaco-vscode-python-default-extension'
import '@codingame/monaco-vscode-yaml-default-extension'
import '@codingame/monaco-vscode-ini-default-extension'
import '@codingame/monaco-vscode-rust-default-extension'
import * as vscode from 'vscode'
import { GuestFileSystem } from './fsguest'
import { GuestTerminalBackend } from './terminal'
import type { Vm } from './vm'

type WorkerSpec = { url: URL; options: WorkerOptions }
const workers: Record<string, WorkerSpec> = {
  editorWorkerService: { url: new URL('monaco-editor/esm/vs/editor/editor.worker.js', import.meta.url), options: { type: 'module' } },
  TextMateWorker: { url: new URL('@codingame/monaco-vscode-textmate-service-override/worker', import.meta.url), options: { type: 'module' } },
  OutputLinkDetectionWorker: { url: new URL('@codingame/monaco-vscode-output-service-override/worker', import.meta.url), options: { type: 'module' } },
  LocalFileSearchWorker: { url: new URL('@codingame/monaco-vscode-search-service-override/worker', import.meta.url), options: { type: 'module' } }
}
;(window as any).MonacoEnvironment = {
  getWorkerUrl: (_: string, label: string) => workers[label]?.url.toString(),
  getWorkerOptions: (_: string, label: string) => workers[label]?.options
}

export const ROOT = vscode.Uri.from({ scheme: 'nixontab', path: '/root' })

export interface WorkbenchHooks {
  mountAgent(el: HTMLElement): { dispose(): void }
}

export async function startWorkbench(container: HTMLElement, vm: Vm, hooks: WorkbenchHooks): Promise<void> {
  registerCustomProvider('nixontab', new GuestFileSystem(vm.kernel, vm.booted) as never)

  // The agent lives on the left (activity bar): the Leptos agent view.
  registerCustomView({
    id: 'nixontab.agent',
    name: 'Agent',
    order: 0,
    location: ViewContainerLocation.Sidebar,
    icon: new URL('icons/agent.svg', document.baseURI).href,
    renderBody(body: HTMLElement) {
      body.classList.add('nx-agent-host')
      const view = hooks.mountAgent(body)
      return { dispose: () => view.dispose() }
    }
  })

  await initialize(
    {
      ...getLog(),
      ...getExtensions({ enableWorkerExtensionHost: false }),
      ...getModel(),
      ...getNotifications(),
      ...getKeybindings({}),
      ...getTextmate(),
      ...getTheme(),
      ...getLanguages(),
      ...getPreferences(),
      ...getBanner(),
      ...getStatusBar(),
      ...getTitleBar(),
      ...getOutput(),
      ...getTerminal(new GuestTerminalBackend(vm)),
      ...getAccessibility(),
      ...getStorage(),
      ...getLifecycle(),
      ...getEnvironment(),
      ...getWorkspaceTrust(),
      ...getWorkingCopy(),
      ...getExplorer(),
      ...getOutline(),
      ...getSnippets(),
      ...getSearch(),
      ...getDialogs(),
      ...getConfiguration(),
      ...getMarkers(),
      ...getBulkEdit(),
      ...getWorkbench(),
      ...getQuickAccess({ isKeybindingConfigurationVisible: () => true, shouldUseGlobalPicker: () => true })
    },
    container,
    {
      workspaceProvider: {
        trusted: true,
        workspace: { folderUri: ROOT },
        open: async () => false
      },
      productConfiguration: { nameShort: 'nixontab', nameLong: 'nixontab' },
      configurationDefaults: {
        'workbench.colorTheme': 'Default Dark Modern',
        'workbench.startupEditor': 'none',
        'window.title': 'nixontab${separator}${activeEditorShort}',
        'files.exclude': { '**/.nixontab-exec-*': true },
        'terminal.integrated.tabs.enabled': false,
        'terminal.integrated.fontFamily': "'JetBrains Mono', 'Cascadia Mono', 'DejaVu Sans Mono', 'Liberation Mono', monospace",
        'editor.fontFamily': "'JetBrains Mono', 'Cascadia Mono', 'DejaVu Sans Mono', 'Liberation Mono', monospace"
      }
    },
    { userHome: ROOT }
  )

  setPartVisibility(Parts.PANEL_PART, true)
  void vscode.commands.executeCommand('workbench.action.terminal.new')
}
