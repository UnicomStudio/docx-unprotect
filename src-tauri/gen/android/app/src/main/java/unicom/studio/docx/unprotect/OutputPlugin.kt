package unicom.studio.docx.unprotect

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class CopyArgs {
    lateinit var tree: String
    lateinit var stem: String
    lateinit var extension: String
}

@InvokeArg
class DocumentUriArgs {
    lateinit var uri: String
}

@TauriPlugin
class OutputPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun pickDirectory(invoke: Invoke) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        )
        try {
            startActivityForResult(invoke, intent, "onDirectoryPicked")
        } catch (error: Exception) {
            invoke.reject(error.message ?: "无法打开文件夹选择器", error)
        }
    }

    @ActivityCallback
    fun onDirectoryPicked(invoke: Invoke, result: ActivityResult) {
        val uri = if (result.resultCode == Activity.RESULT_OK) result.data?.data else null
        invoke.resolve(JSObject().put("path", uri?.toString()))
    }

    private fun displayName(uri: Uri): String? {
        return activity.contentResolver.query(
            uri, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null
        )?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null }
    }

    @Command
    fun documentName(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(DocumentUriArgs::class.java)
            invoke.resolve(JSObject().put("name", displayName(Uri.parse(args.uri))))
        } catch (error: Exception) {
            invoke.reject("无法读取文档名称", error)
        }
    }

    @Synchronized
    @Command
    fun createCopy(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(CopyArgs::class.java)
            val mimeType = when (args.extension) {
                "doc" -> "application/msword"
                "docx" -> "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                else -> error("不支持的副本格式")
            }
            val tree = Uri.parse(args.tree)
            val resolver = activity.contentResolver
            val directoryId = DocumentsContract.getTreeDocumentId(tree)
            val directory = DocumentsContract.buildDocumentUriUsingTree(tree, directoryId)
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, directoryId)
            val existing = resolver.query(
                children, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null
            )?.use { cursor ->
                buildSet<String> {
                    while (cursor.moveToNext()) {
                        cursor.getString(0)?.let { add(it.lowercase()) }
                    }
                }
            } ?: error("无法读取输出文件夹")

            var number = 1
            var name = "${args.stem}.${args.extension}"
            while (name.lowercase() in existing) {
                number++
                name = "${args.stem} ($number).${args.extension}"
            }

            val uri = DocumentsContract.createDocument(
                resolver, directory,
                mimeType, name
            ) ?: error("无法创建解锁副本")

            // A provider can adjust the display name, for example when another app creates a file.
            val actualName = runCatching { displayName(uri) }.getOrNull() ?: name
            invoke.resolve(JSObject().put("name", actualName).put("path", uri.toString()))
        } catch (error: Exception) {
            invoke.reject(error.message ?: "无法创建解锁副本", error)
        }
    }

    @Command
    fun deleteCopy(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(DocumentUriArgs::class.java)
            check(DocumentsContract.deleteDocument(activity.contentResolver, Uri.parse(args.uri)))
            invoke.resolve()
        } catch (error: Exception) {
            invoke.reject(error.message ?: "无法移除未完成的副本", error)
        }
    }
}
