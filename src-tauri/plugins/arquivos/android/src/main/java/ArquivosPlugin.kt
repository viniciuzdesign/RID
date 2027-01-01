package com.viniciuzdesign.rid.arquivos

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Intent
import androidx.activity.result.ActivityResult
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException

/** Classe própria para não colidir com o FileProvider do modelo do Tauri. */
class BackupProvider : FileProvider()

@InvokeArg
class ArgsEnviar {
    lateinit var nome: String
    lateinit var texto: String
}

@TauriPlugin
class ArquivosPlugin(private val activity: Activity) : Plugin(activity) {
    private companion object {
        const val DRIVE = "com.google.android.apps.docs"
        const val MAXIMO = 20 * 1024 * 1024
        const val GUARDADOS = 3
    }

    /** Grava o arquivo e abre "Salvar no Drive". Sem o Drive, oferece os outros apps. */
    @Command
    fun enviar(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(ArgsEnviar::class.java)
            if (args.nome.contains('/') || args.nome.startsWith(".")) throw IOException("nome inválido")
            val pasta = File(activity.filesDir, "backup")
            pasta.mkdirs()
            val arquivo = File(pasta, args.nome)
            arquivo.writeText(args.texto, Charsets.UTF_8)
            pasta.listFiles()
                ?.filter { it != arquivo }
                ?.sortedByDescending { it.lastModified() }
                ?.drop(GUARDADOS - 1)
                ?.forEach { it.delete() }

            val uri = FileProvider.getUriForFile(activity, activity.packageName + ".backup", arquivo)
            val intent = Intent(Intent.ACTION_SEND).apply {
                type = "application/json"
                putExtra(Intent.EXTRA_STREAM, uri)
                putExtra(Intent.EXTRA_SUBJECT, args.nome)
                putExtra(Intent.EXTRA_TITLE, args.nome)
                clipData = ClipData.newRawUri(args.nome, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val drive = try {
                activity.startActivity(Intent(intent).setPackage(DRIVE))
                true
            } catch (e: ActivityNotFoundException) {
                activity.startActivity(Intent.createChooser(intent, "Guardar backup"))
                false
            }
            invoke.resolve(JSObject().apply { put("drive", drive) })
        } catch (e: Exception) {
            invoke.reject("Não foi possível criar o backup neste celular.", e)
        }
    }

    /** Abre o seletor de arquivos. O tipo varia conforme o Drive, então aceita todos. */
    @Command
    fun escolher(invoke: Invoke) {
        try {
            val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "*/*"
            }
            startActivityForResult(invoke, intent, "arquivoEscolhido")
        } catch (e: Exception) {
            invoke.reject("Não foi possível abrir a escolha de arquivos neste celular.", e)
        }
    }

    /** Sem arquivo escolhido, responde sem "texto". A leitura pode vir da internet: vai fora da tela. */
    @ActivityCallback
    fun arquivoEscolhido(invoke: Invoke, result: ActivityResult) {
        val uri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null) {
            invoke.resolve(JSObject())
            return
        }
        Thread {
            try {
                val saida = ByteArrayOutputStream()
                val entrada = activity.contentResolver.openInputStream(uri) ?: throw IOException("vazio")
                entrada.use {
                    val bloco = ByteArray(65536)
                    while (true) {
                        val n = it.read(bloco)
                        if (n < 0) break
                        saida.write(bloco, 0, n)
                        if (saida.size() > MAXIMO) throw IOException("grande demais")
                    }
                }
                invoke.resolve(JSObject().apply { put("texto", String(saida.toByteArray(), Charsets.UTF_8)) })
            } catch (e: Exception) {
                invoke.reject("Não foi possível ler esse arquivo. Verifique a internet e tente de novo.", e)
            }
        }.start()
    }
}
