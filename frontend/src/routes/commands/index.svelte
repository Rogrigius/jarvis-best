<script lang="ts">
    import {
        Notification, Space, Button, Group, Stack, Text,
        Accordion, ActionIcon, Modal, TextInput,
        Card, Badge, Divider, Center, Title, Textarea,
        NativeSelect
    } from "@svelteuidev/core"
    import {
        Plus, Trash, Pencil1, Play, Archive,
        MagnifyingGlass, Reload, Check, Symbol
    } from "radix-icons-svelte"
    import { onMount } from "svelte"
    import { invoke } from "@tauri-apps/api/core"

    import HDivider from "@/components/elements/HDivider.svelte"
    import Footer from "@/components/Footer.svelte"
    import { translations, translate, currentLanguage, assistantVoice } from "@/stores"

    $: t = (key: string) => translate($translations, key)

    interface Command {
        id: String;
        type: String;
        description: String;
        phrases: Record<string, String[]>;
        sounds: Record<string, String[]>;
        cli_cmd: String;
        cli_args: String[];
        folder: String;
    }

    let commands: Command[] = []
    let loading = true
    let error = ""

    let availableSounds: string[] = []
    let editingCommand: Partial<Command> | null = null
    let showEditor = false
    let folders: string[] = []

    let phrasesInput = ""
    let argsInput = ""
    let folderInput = ""
    let isNewFolder = false

    async function loadCommands() {
        loading = true
        try {
            commands = await invoke<Command[]>("get_commands_list")
            folders = [...new Set(commands.map(c => String(c.folder)))].sort()
            if (folders.length === 0) folders = ["custom"]
        } catch (err) {
            error = String(err)
        } finally {
            loading = false
        }
    }

    async function loadSounds() {
        try {
            availableSounds = await invoke<string[]>("get_available_sounds", {
                voiceId: $assistantVoice,
                lang: $currentLanguage
            })
        } catch (err) {
            console.error("Failed to load sounds", err)
        }
    }

    function createNewCommand() {
        editingCommand = {
            id: `cmd_${Date.now()}`,
            type: "cli",
            description: "",
            phrases: { ru: [] },
            sounds: { ru: [] },
            cli_cmd: "",
            cli_args: [],
            folder: folders[0] || "custom"
        }
        phrasesInput = ""
        argsInput = ""
        folderInput = String(editingCommand.folder)
        isNewFolder = false
        showEditor = true
    }

    function editCommand(cmd: Command) {
        editingCommand = JSON.parse(JSON.stringify(cmd))
        phrasesInput = (editingCommand?.phrases?.ru || []).join("\n")
        argsInput = (editingCommand?.cli_args || []).join("\n")
        folderInput = String(editingCommand?.folder)
        isNewFolder = false
        showEditor = true
    }

    async function saveCommand() {
        if (!editingCommand) return

        editingCommand.folder = folderInput;
        editingCommand.phrases = {
            ru: phrasesInput.split("\n").map(p => p.trim()).filter(p => p.length > 0)
        }
        editingCommand.cli_args = argsInput.split("\n").map(a => a.trim()).filter(a => a.length > 0)

        try {
            await invoke("save_command", {
                cmd: editingCommand,
                folder: String(editingCommand.folder)
            })
            showEditor = false
            await loadCommands()
        } catch (err) {
            alert(String(err))
        }
    }

    async function deleteCommand(id: string) {
        if (!confirm("Удалить команду?")) return
        try {
            await invoke("delete_command", { id })
            await loadCommands()
        } catch (err) {
            alert(String(err))
        }
    }

    function playSound(sound: string) {
        invoke("play_voice_sound", {
            voiceId: $assistantVoice,
            lang: $currentLanguage,
            soundName: sound
        })
    }

    function toggleSoundSelection(sound: string) {
        if (!editingCommand) return;
        if (!editingCommand.sounds) editingCommand.sounds = {};
        const currentSounds = editingCommand.sounds.ru || [];
        if (currentSounds.includes(sound)) {
            editingCommand.sounds.ru = currentSounds.filter(s => s !== sound);
        } else {
            editingCommand.sounds.ru = [...currentSounds, sound];
        }
    }

    onMount(() => {
        loadCommands()
        loadSounds()
    })

    let searchQuery = ""
    $: filteredCommands = searchQuery
        ? commands.filter(c =>
            String(c.id).toLowerCase().includes(searchQuery.toLowerCase()) ||
            (c.description && String(c.description).toLowerCase().includes(searchQuery.toLowerCase())) ||
            (c.phrases.ru && c.phrases.ru.some(p => p.toLowerCase().includes(searchQuery.toLowerCase())))
          )
        : commands

    $: groupedCommands = folders.reduce((acc, folder) => {
        acc[folder] = filteredCommands.filter(c => String(c.folder) === folder)
        return acc
    }, {} as Record<string, Command[]>)

</script>

<div class="commands-page">
    <Group position="apart" mb="md">
        <Title order={2}>Редактор команд</Title>
        <Group>
            <Button variant="outline" on:click={loadCommands} title="Обновить">
                <Reload size={18} />
            </Button>
            <Button color="blue" on:click={createNewCommand}>
                <Plus size={18} slot="leftIcon" />
                Создать команду
            </Button>
        </Group>
    </Group>

    <TextInput
        placeholder="Поиск по фразам или ID..."
        bind:value={searchQuery}
        mb="lg"
        icon={MagnifyingGlass}
    />

    {#if loading}
        <Center>
            <Stack align="center">
                <Symbol size={48} class="spinning" />
                <Text>Загрузка команд...</Text>
            </Stack>
        </Center>
    {:else if error}
        <Notification color="red" title="Ошибка" icon={Check}>
            {error}
        </Notification>
    {:else}
        <Accordion variant="separated">
            {#each Object.entries(groupedCommands) as [folder, folderCmds]}
                {#if folderCmds.length > 0 || !searchQuery}
                    <Accordion.Item value={folder}>
                        <div slot="control">
                            <Group>
                                <Archive size={18} />
                                <Text weight={600}>{folder}</Text>
                                <Badge color="gray">{folderCmds.length}</Badge>
                            </Group>
                        </div>

                        <Stack spacing="xs">
                            {#each folderCmds as cmd}
                                <Card withBorder padding="sm" radius="md">
                                    <Group position="apart">
                                        <Stack spacing={2} style="flex: 1">
                                            <Group spacing="xs">
                                                <Text weight={700}>{cmd.id}</Text>
                                                <Badge size="xs" variant="outline">{cmd.type}</Badge>
                                            </Group>
                                            <Text size="sm" color="dimmed">{cmd.description || "Нет описания"}</Text>
                                            <div class="phrases-list">
                                                {#each (cmd.phrases.ru || []) as phrase}
                                                    <Badge size="sm" color="blue" variant="light" mr={4} mb={4}>{phrase}</Badge>
                                                {/each}
                                            </div>
                                        </Stack>
                                        <Group spacing="xs">
                                            <ActionIcon color="blue" variant="light" on:click={() => editCommand(cmd)}>
                                                <Pencil1 size={18} />
                                            </ActionIcon>
                                            <ActionIcon color="red" variant="light" on:click={() => deleteCommand(String(cmd.id))}>
                                                <Trash size={18} />
                                            </ActionIcon>
                                        </Group>
                                    </Group>
                                </Card>
                            {/each}
                            {#if folderCmds.length === 0}
                                <Text size="sm" color="dimmed" align="center" py="md">В этой папке пока нет команд</Text>
                            {/if}
                        </Stack>
                    </Accordion.Item>
                {/if}
            {/each}
        </Accordion>
    {/if}

    <Modal
        opened={showEditor}
        on:close={() => showEditor = false}
        title={editingCommand?.id ? `Редактирование: ${editingCommand.id}` : "Новая команда"}
        size="lg"
    >
        {#if editingCommand}
            <Stack spacing="md">
                <TextInput label="ID команды (уникальный)" bind:value={editingCommand.id} required />
                <TextInput label="Описание" bind:value={editingCommand.description} />

                <Group grow align="flex-end">
                    {#if !isNewFolder}
                        <NativeSelect
                            label="Папка"
                            data={folders}
                            bind:value={folderInput}
                        />
                        <Button variant="subtle" size="xs" on:click={() => isNewFolder = true}>Новая папка</Button>
                    {:else}
                        <TextInput label="Название новой папки" bind:value={folderInput} />
                        <Button variant="subtle" size="xs" on:click={() => isNewFolder = false}>Выбрать из списка</Button>
                    {/if}
                </Group>

                <Divider label="Активация (фразы)" labelPosition="center" />

                <Textarea
                    label="Фразы (RU) - по одной на строку"
                    placeholder="Например: открой браузер"
                    bind:value={phrasesInput}
                    autosize
                    minRows={2}
                />

                <Divider label="Действие" labelPosition="center" />

                <NativeSelect
                    label="Тип действия"
                    data={[
                        { label: "Запуск программы / CLI", value: "cli" },
                        { label: "Lua скрипт (только чтение)", value: "lua" }
                    ]}
                    bind:value={editingCommand.type}
                />

                {#if editingCommand.type === 'cli'}
                    <TextInput label="Команда" bind:value={editingCommand.cli_cmd} placeholder="например: start" />
                    <Textarea
                        label="Аргументы - по одному на строку"
                        placeholder="например: https://google.com"
                        bind:value={argsInput}
                        autosize
                        minRows={1}
                    />
                {/if}

                <Divider label="Ответ голосом" labelPosition="center" />

                <Text size="sm" weight={500}>Выберите звуковые файлы для ответа:</Text>
                <div class="sounds-grid">
                    {#each availableSounds as sound}
                        <div class="sound-item">
                            <Button
                                variant={editingCommand.sounds?.ru?.includes(sound) ? 'filled' : 'light'}
                                size="xs"
                                on:click={() => toggleSoundSelection(sound)}
                                style="flex: 1"
                            >
                                {sound}
                            </Button>
                            <ActionIcon variant="outline" size="sm" on:click={() => playSound(sound)}>
                                <Play size={14} />
                            </ActionIcon>
                        </div>
                    {/each}
                </div>

                <Group position="right" mt="xl">
                    <Button variant="outline" on:click={() => showEditor = false}>Отмена</Button>
                    <Button on:click={saveCommand}>Сохранить</Button>
                </Group>
            </Stack>
        {/if}
    </Modal>

    <Space h="xl" />
    <HDivider />
    <Footer />
</div>

<style>
    .commands-page {
        padding: 0 10px;
    }
    .phrases-list {
        margin-top: 5px;
    }
    .sounds-grid {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
        gap: 8px;
        max-height: 200px;
        overflow-y: auto;
        padding: 5px;
        border: 1px solid rgba(0,0,0,0.1);
        border-radius: 4px;
    }
    .sound-item {
        display: flex;
        gap: 4px;
        align-items: center;
    }
    :global(.spinning) {
        animation: spin 1s linear infinite;
    }
    @keyframes spin {
        from { transform: rotate(0deg); }
        to { transform: rotate(360deg); }
    }
</style>