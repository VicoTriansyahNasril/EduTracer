import 'dart:typed_data';

import 'package:dio/dio.dart';
import 'package:file_picker/file_picker.dart' as picker;
import 'package:url_launcher/url_launcher.dart';

import 'assignment_models.dart';
import 'assignments_api.dart';

/// A file chosen by the user, read into memory (attachments are ≤ 20 MB).
class PickedFile {
  const PickedFile({
    required this.name,
    required this.bytes,
    required this.contentType,
  });

  final String name;
  final Uint8List bytes;
  final String contentType;

  int get size => bytes.length;
}

/// File extensions the API accepts, with their content types.
const attachmentTypes = {
  'pdf': 'application/pdf',
  'jpg': 'image/jpeg',
  'jpeg': 'image/jpeg',
  'png': 'image/png',
  'webp': 'image/webp',
  'heic': 'image/heic',
  'docx':
      'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  'xlsx': 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  'pptx': 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  'txt': 'text/plain',
  'zip': 'application/zip',
};

/// Content type for [filename] from its extension; null when not allowed.
String? contentTypeFor(String filename) {
  final dot = filename.lastIndexOf('.');
  if (dot < 0) return null;
  return attachmentTypes[filename.substring(dot + 1).toLowerCase()];
}

/// Lets the user choose files (abstracted so widget tests need no plugin).
abstract interface class FilePickerSource {
  /// Empty when cancelled. Files of unsupported types are skipped.
  Future<List<PickedFile>> pick();
}

class PlatformFilePicker implements FilePickerSource {
  const PlatformFilePicker();

  @override
  Future<List<PickedFile>> pick() async {
    final files = await picker.FilePicker.pickFiles(
      type: picker.FileType.custom,
      allowedExtensions: attachmentTypes.keys.toList(),
    );
    final out = <PickedFile>[];
    for (final f in files) {
      final type = contentTypeFor(f.name);
      if (type == null) continue;
      out.add(
        PickedFile(
          name: f.name,
          bytes: await f.readAsBytes(),
          contentType: type,
        ),
      );
    }
    return out;
  }
}

/// Opens a URL outside the app (browser / viewer).
abstract interface class UrlOpener {
  Future<bool> open(Uri uri);
}

class LauncherUrlOpener implements UrlOpener {
  const LauncherUrlOpener();

  @override
  Future<bool> open(Uri uri) =>
      launchUrl(uri, mode: LaunchMode.externalApplication);
}

/// Uploads attachments (API ticket + direct PUT to object storage) and
/// opens downloads.
class FileTransfer {
  FileTransfer(
    this._api,
    this._storage, {
    this.picker = const PlatformFilePicker(),
    this.opener = const LauncherUrlOpener(),
  });

  final AssignmentsApi _api;

  /// No interceptors: presigned URLs must not carry the API bearer token.
  final Dio _storage;
  final FilePickerSource picker;
  final UrlOpener opener;

  Future<Attachment> upload(AttachmentPurpose purpose, PickedFile file) async {
    final ticket = await _api.createUpload(
      purpose: purpose,
      filename: file.name,
      contentType: file.contentType,
      sizeBytes: file.size,
    );
    final put = ticket.upload;
    try {
      await _storage.request<void>(
        put.url,
        data: Stream.fromIterable([file.bytes]),
        options: Options(
          method: put.method,
          headers: {...put.headers},
          // Presigned URLs answer XML errors; any non-2xx is a failure.
          responseType: ResponseType.plain,
        ),
      );
    } on DioException {
      throw const AssignmentException(AssignmentFailure.uploadFailed);
    }
    return ticket.attachment;
  }

  /// Opens a presigned download of [attachment] outside the app.
  Future<void> open(Attachment attachment) async {
    final get = await _api.downloadUrl(attachment.id);
    final ok = await opener.open(Uri.parse(get.url));
    if (!ok) throw const AssignmentException(AssignmentFailure.unknown);
  }
}
