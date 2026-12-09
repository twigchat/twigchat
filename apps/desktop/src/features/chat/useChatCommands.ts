import { invoke } from '@tauri-apps/api/core'
import { computed, onScopeDispose, ref, watch } from 'vue'
import type { ChannelAccess } from '../account/useTwitchAccount'
import { parseWhisperCommand } from '../whispers/whisperCommand'
import type { WhisperThread } from '../whispers/useWhispers'
import { commandHelp, matchingCommands, parseChatCommand } from './chatCommands'
import type { Conversation } from './conversation'

interface CommandContext {
  conversation: Conversation
  access?: ChannelAccess
  resolveRecipient?: (login: string) => Promise<WhisperThread | undefined>
}

export function useChatCommands(
  context: Readonly<CommandContext>,
  openWhisper: (id: string) => void,
  showCommands: () => void,
  openProfile: (login: string) => void,
) {
  const command = computed(() => parseChatCommand(context.conversation.draft))
  const busy = ref(false)
  const feedback = ref('')
  let revision = 0

  function invalidate() {
    revision++
    feedback.value = ''
    busy.value = false
  }

  watch(() => [context.conversation.draft, context.access], invalidate, { flush: 'sync' })
  onScopeDispose(invalidate)

  async function run() {
    const action = command.value
    const viewer = context.access

    if (!action || busy.value) return
    if (context.access?.platform === 'kick') {
      feedback.value = 'Kick slash commands are unavailable in Twigchat.'
      return
    }
    if (!action.name) {
      if (matchingCommands(context.conversation.draft).length) return showCommands()

      feedback.value = `${action.word} isn't supported in Twigchat. Use Twitch's chat for this command, or /help for available commands.`
      return
    }

    if (action.name === '/help') {
      feedback.value = commandHelp
      return
    }
    if (action.name === '/me') {
      feedback.value = 'Type /me followed by a message.'
      return
    }
    if (action.name === '/user') {
      const login = action.argument.replace(/^@/, '').toLowerCase()
      if (!/^[a-z0-9_]{1,25}$/.test(login)) {
        feedback.value = 'Type /user followed by a Twitch login.'
        return
      }

      context.conversation.editDraft('')
      openProfile(login)
      return
    }

    const started = revision
    busy.value = true
    try {
      if (action.name === '/w') {
        const whisper = parseWhisperCommand(context.conversation.draft)

        if (!whisper) throw 'Type /w followed by a Twitch login.'
        if (!context.resolveRecipient) throw 'Open Twigchat to start a whisper.'

        const thread = await context.resolveRecipient(whisper.login)

        if (!thread || started !== revision) return

        if (whisper.draft) thread.draft += (thread.draft ? ' ' : '') + whisper.draft
        context.conversation.editDraft('')
        openWhisper(thread.id)
        return
      }

      if (viewer?.kind !== 'viewer') throw 'Sign in to Twitch to use /color.'

      const color = await invoke<string>('viewer_chat_color', {
        viewerId: viewer.viewerId,
        generation: viewer.generation,
        color: action.argument || null,
      })

      if (started !== revision) return

      context.conversation.editDraft('')
      feedback.value = color
        ? `@${viewer.viewerLogin}'s Twitch name color is ${color}.`
        : `@${viewer.viewerLogin} uses Twitch's default name color.`
    } catch (error) {
      if (started === revision)
        feedback.value =
          typeof error === 'string' ? error : "Couldn't complete this Twitch command."
    } finally {
      if (started === revision) busy.value = false
    }
  }

  return {
    command: computed(() => {
      const action = command.value
      return (
        !!action &&
        !(context.access?.platform !== 'kick' && action.name === '/me' && action.argument)
      )
    }),
    busy,
    feedback,
    run,
  }
}
