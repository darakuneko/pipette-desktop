// SPDX-License-Identifier: GPL-2.0-or-later
// Connected-view overlay modals: Unlock dialog, lighting configurator,
// Combo/AltRepeatKey/KeyOverride panels, startup notifications, the
// missing-key-label dialog, the ja-removed banner, and the approval of
// MCP writes.

import { useCallback, useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { UnlockDialog } from './editors/UnlockDialog'
import { ModalCloseButton } from './editors/ModalCloseButton'
import { RGBConfigurator } from './editors/RGBConfigurator'
import { ComboPanelModal } from './editors/ComboPanelModal'
import { AltRepeatKeyPanelModal } from './editors/AltRepeatKeyPanelModal'
import { KeyOverridePanelModal } from './editors/KeyOverridePanelModal'
import { NotificationModal } from './NotificationModal'
import { StartupUpdateModal } from './UpdateAvailableModal'
import { MissingKeyLabelDialog } from './key-labels/MissingKeyLabelDialog'
import { JaRemovedBanner } from './i18n-packs/JaRemovedBanner'
import { McpApprovalModal } from '../mcp/McpApprovalModal'
import { MCP_UNLOCK_CLOSE_EVENT } from '../mcp/unlock-gate'
import type { decodeLayoutOptions } from '../../shared/kle/layout-options'
import type { deserializeAllMacros } from '../../shared/macro'
import type { useDeviceConnection } from '../hooks/useDeviceConnection'
import type { useKeyboard } from '../hooks/useKeyboard'
import type { useEditorUIState } from '../hooks/useEditorUIState'
import type { UseDevicePrefsReturn } from '../hooks/useDevicePrefs'
import type { useHubState } from '../hooks/useHubState'
import type { useStartupNotification } from '../hooks/useStartupNotification'
import type { UpdateCheckState } from '../hooks/useUpdateCheck'
import type { useMissingKeyLabelNotice } from '../hooks/useMissingKeyLabelNotice'

interface Props {
  device: ReturnType<typeof useDeviceConnection>
  keyboard: ReturnType<typeof useKeyboard>
  editorUI: ReturnType<typeof useEditorUIState>
  devicePrefs: UseDevicePrefsReturn
  hub: ReturnType<typeof useHubState>
  startupNotification: ReturnType<typeof useStartupNotification>
  updateCheck: UpdateCheckState
  missingKeyLabel: ReturnType<typeof useMissingKeyLabelNotice>
  decodedLayoutOptions: ReturnType<typeof decodeLayoutOptions>
  deserializedMacros: ReturnType<typeof deserializeAllMacros> | undefined
}

export function AppModals({
  device,
  keyboard,
  editorUI,
  devicePrefs,
  hub,
  startupNotification,
  updateCheck,
  missingKeyLabel,
  decodedLayoutOptions,
  deserializedMacros,
}: Props) {
  const { t } = useTranslation()
  const api = window.vialAPI
  const { setPollSuspended } = device
  const { setShowUnlockDialog, setUnlockMacroWarning } = editorUI
  const { rejectPendingUnlock } = keyboard

  // Closes the unlock dialog without an unlock: its disconnect path, and an
  // MCP write that stopped waiting for the unlock (unlock-gate.ts).
  const closeUnlockDialog = useCallback(() => {
    setPollSuspended(false)
    setShowUnlockDialog(false)
    setUnlockMacroWarning(false)
    rejectPendingUnlock()
  }, [setPollSuspended, setShowUnlockDialog, setUnlockMacroWarning, rejectPendingUnlock])

  // The dialog stops the device polls. However it closes, also when a
  // disconnect resets the UI or takes this view away, they start again.
  const unlockShown = editorUI.showUnlockDialog && !device.isDummy
  useEffect(() => (unlockShown ? () => setPollSuspended(false) : undefined), [unlockShown, setPollSuspended])

  useEffect(() => {
    window.addEventListener(MCP_UNLOCK_CLOSE_EVENT, closeUnlockDialog)
    return () => window.removeEventListener(MCP_UNLOCK_CLOSE_EVENT, closeUnlockDialog)
  }, [closeUnlockDialog])

  return (
    <>
      <McpApprovalModal unlockDialogOpen={unlockShown} />
      {unlockShown && (
        <UnlockDialog
          keys={keyboard.layout?.keys ?? []}
          unlockKeys={keyboard.unlockStatus.keys}
          layoutOptions={decodedLayoutOptions}
          unlockStart={async () => {
            device.setPollSuspended(true)
            // From the start of a sequence until the keys have been held, the
            // firmware ignores every write, so none is started on a keyboard
            // that is unlocked or already in one.
            const status = await api.getUnlockStatus()
            if (!status.unlocked && !status.inProgress) await api.unlockStart()
          }}
          unlockPoll={api.unlockPoll}
          onComplete={async () => {
            device.setPollSuspended(false)
            editorUI.setShowUnlockDialog(false)
            editorUI.setUnlockMacroWarning(false)
            await keyboard.refreshUnlockStatus()
          }}
          onDisconnect={closeUnlockDialog}
          macroWarning={editorUI.unlockMacroWarning}
        />
      )}

      {editorUI.showLightingModal && editorUI.lightingSupported && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
          data-testid="lighting-modal-backdrop"
          onClick={() => editorUI.setShowLightingModal(false)}
        >
          <div
            className="w-modal-app max-w-modal-vw max-h-modal-80vh overflow-y-auto rounded-lg bg-surface-alt p-6 shadow-xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="mb-4 flex items-center justify-between">
              <h3 className="text-lg font-semibold">{t('editor.lighting.title')}</h3>
              <ModalCloseButton testid="lighting-modal-close" onClick={() => editorUI.setShowLightingModal(false)} />
            </div>
            <RGBConfigurator
              lightingType={keyboard.definition?.lighting}
              backlightBrightness={keyboard.backlightBrightness}
              backlightEffect={keyboard.backlightEffect}
              rgblightBrightness={keyboard.rgblightBrightness}
              rgblightEffect={keyboard.rgblightEffect}
              rgblightEffectSpeed={keyboard.rgblightEffectSpeed}
              rgblightHue={keyboard.rgblightHue}
              rgblightSat={keyboard.rgblightSat}
              vialRGBVersion={keyboard.vialRGBVersion}
              vialRGBMode={keyboard.vialRGBMode}
              vialRGBSpeed={keyboard.vialRGBSpeed}
              vialRGBHue={keyboard.vialRGBHue}
              vialRGBSat={keyboard.vialRGBSat}
              vialRGBVal={keyboard.vialRGBVal}
              vialRGBMaxBrightness={keyboard.vialRGBMaxBrightness}
              vialRGBSupported={keyboard.vialRGBSupported}
              onSetBacklightBrightness={keyboard.setBacklightBrightness}
              onSetBacklightEffect={keyboard.setBacklightEffect}
              onSetRgblightBrightness={keyboard.setRgblightBrightness}
              onSetRgblightEffect={keyboard.setRgblightEffect}
              onSetRgblightEffectSpeed={keyboard.setRgblightEffectSpeed}
              onSetRgblightColor={keyboard.setRgblightColor}
              onSetVialRGBMode={keyboard.setVialRGBMode}
              onSetVialRGBSpeed={keyboard.setVialRGBSpeed}
              onSetVialRGBColor={keyboard.setVialRGBColor}
              onSetVialRGBBrightness={keyboard.setVialRGBBrightness}
              onSetVialRGBHSV={keyboard.setVialRGBHSV}
              onSave={api.saveLighting}
            />
          </div>
        </div>
      )}

      {editorUI.comboSupported && editorUI.comboInitialIndex !== null && (
        <ComboPanelModal
          entries={keyboard.comboEntries}
          onSetEntry={keyboard.setComboEntry}
          initialIndex={editorUI.comboInitialIndex}
          unlocked={keyboard.unlockStatus.unlocked}
          onUnlock={() => editorUI.setShowUnlockDialog(true)}
          tapDanceEntries={keyboard.tapDanceEntries}
          deserializedMacros={deserializedMacros}
          quickSelect={devicePrefs.quickSelect}
          splitKeyMode={devicePrefs.splitKeyMode}
          basicViewType={devicePrefs.basicViewType}
          vialProtocol={keyboard.vialProtocol}
          onClose={() => editorUI.setComboInitialIndex(null)}
          hubOrigin={hub.hubReady ? hub.hubOrigin : undefined}
          hubNeedsDisplayName={hub.hubReady && !hub.hubCanUpload}
          hubUploading={hub.favHubUploading}
          hubUploadResult={hub.favHubUploadResult}
          onUploadToHub={hub.hubCanUpload ? (entryId) => hub.handleFavUploadToHub('combo', entryId) : undefined}
          onUpdateOnHub={hub.hubCanUpload ? (entryId) => hub.handleFavUpdateOnHub('combo', entryId) : undefined}
          onRemoveFromHub={hub.hubReady ? (entryId) => hub.handleFavRemoveFromHub('combo', entryId) : undefined}
          onRenameOnHub={hub.hubReady ? hub.handleFavRenameOnHub : undefined}
        />
      )}

      {editorUI.altRepeatKeySupported && editorUI.altRepeatKeyInitialIndex !== null && (
        <AltRepeatKeyPanelModal
          entries={keyboard.altRepeatKeyEntries}
          onSetEntry={keyboard.setAltRepeatKeyEntry}
          initialIndex={editorUI.altRepeatKeyInitialIndex}
          unlocked={keyboard.unlockStatus.unlocked}
          onUnlock={() => editorUI.setShowUnlockDialog(true)}
          tapDanceEntries={keyboard.tapDanceEntries}
          deserializedMacros={deserializedMacros}
          quickSelect={devicePrefs.quickSelect}
          splitKeyMode={devicePrefs.splitKeyMode}
          basicViewType={devicePrefs.basicViewType}
          vialProtocol={keyboard.vialProtocol}
          onClose={() => editorUI.setAltRepeatKeyInitialIndex(null)}
          hubOrigin={hub.hubReady ? hub.hubOrigin : undefined}
          hubNeedsDisplayName={hub.hubReady && !hub.hubCanUpload}
          hubUploading={hub.favHubUploading}
          hubUploadResult={hub.favHubUploadResult}
          onUploadToHub={hub.hubCanUpload ? (entryId) => hub.handleFavUploadToHub('altRepeatKey', entryId) : undefined}
          onUpdateOnHub={hub.hubCanUpload ? (entryId) => hub.handleFavUpdateOnHub('altRepeatKey', entryId) : undefined}
          onRemoveFromHub={hub.hubReady ? (entryId) => hub.handleFavRemoveFromHub('altRepeatKey', entryId) : undefined}
          onRenameOnHub={hub.hubReady ? hub.handleFavRenameOnHub : undefined}
        />
      )}

      {editorUI.keyOverrideSupported && editorUI.keyOverrideInitialIndex !== null && (
        <KeyOverridePanelModal
          entries={keyboard.keyOverrideEntries}
          onSetEntry={keyboard.setKeyOverrideEntry}
          initialIndex={editorUI.keyOverrideInitialIndex}
          unlocked={keyboard.unlockStatus.unlocked}
          onUnlock={() => editorUI.setShowUnlockDialog(true)}
          tapDanceEntries={keyboard.tapDanceEntries}
          deserializedMacros={deserializedMacros}
          quickSelect={devicePrefs.quickSelect}
          splitKeyMode={devicePrefs.splitKeyMode}
          basicViewType={devicePrefs.basicViewType}
          vialProtocol={keyboard.vialProtocol}
          onClose={() => editorUI.setKeyOverrideInitialIndex(null)}
          hubOrigin={hub.hubReady ? hub.hubOrigin : undefined}
          hubNeedsDisplayName={hub.hubReady && !hub.hubCanUpload}
          hubUploading={hub.favHubUploading}
          hubUploadResult={hub.favHubUploadResult}
          onUploadToHub={hub.hubCanUpload ? (entryId) => hub.handleFavUploadToHub('keyOverride', entryId) : undefined}
          onUpdateOnHub={hub.hubCanUpload ? (entryId) => hub.handleFavUpdateOnHub('keyOverride', entryId) : undefined}
          onRemoveFromHub={hub.hubReady ? (entryId) => hub.handleFavRemoveFromHub('keyOverride', entryId) : undefined}
          onRenameOnHub={hub.hubReady ? hub.handleFavRenameOnHub : undefined}
        />
      )}

      {startupNotification.visible && (
        <NotificationModal
          notifications={startupNotification.notifications}
          onClose={startupNotification.dismiss}
        />
      )}
      <StartupUpdateModal updateCheck={updateCheck} />

      <MissingKeyLabelDialog
        open={missingKeyLabel.missingName !== null}
        missingName={missingKeyLabel.missingName ?? ''}
        onClose={() => {
          missingKeyLabel.dismiss()
          // Flip the active layout to qwerty so the dropdown reflects
          // the fallback and `pipette_settings.json` is updated by
          // useDevicePrefs' own save path. Without this the next
          // connect would still hit the same missing id.
          devicePrefs.setLayout('qwerty')
        }}
      />
      <JaRemovedBanner />
    </>
  )
}
