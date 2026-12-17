import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/assignment_models.dart';
import '../data/assignments_api.dart';
import '../data/file_transfer.dart';

IconData _iconFor(String contentType) => switch (contentType) {
  'application/pdf' => Icons.picture_as_pdf_outlined,
  final t when t.startsWith('image/') => Icons.image_outlined,
  'application/zip' => Icons.folder_zip_outlined,
  _ => Icons.description_outlined,
};

/// One file: tap opens a presigned download; [onRemove] shows a remove
/// button (forms).
class AttachmentTile extends StatelessWidget {
  const AttachmentTile({super.key, required this.attachment, this.onRemove});

  final Attachment attachment;
  final VoidCallback? onRemove;

  Future<void> _open(BuildContext context) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await context.read<FileTransfer>().open(attachment);
    } on AssignmentException catch (e) {
      messenger.showSnackBar(
        SnackBar(content: Text(assignmentMessage(e.failure))),
      );
    }
  }

  @override
  Widget build(BuildContext context) => ListTile(
    contentPadding: EdgeInsets.zero,
    leading: Icon(_iconFor(attachment.contentType)),
    title: Text(
      attachment.filename,
      maxLines: 2,
      overflow: TextOverflow.ellipsis,
    ),
    subtitle: Text(formatBytes(attachment.sizeBytes)),
    onTap: () => _open(context),
    trailing: onRemove == null
        ? const Icon(Icons.download_outlined, semanticLabel: 'Unduh')
        : IconButton(
            tooltip: 'Hapus lampiran',
            icon: const Icon(Icons.close),
            onPressed: onRemove,
          ),
  );
}

/// Picks files, uploads them for [purpose] and reports them through
/// [onUploaded]; shows progress while uploading.
class AddAttachmentButton extends StatefulWidget {
  const AddAttachmentButton({
    super.key,
    required this.purpose,
    required this.onUploaded,
    this.enabled = true,
  });

  final AttachmentPurpose purpose;
  final ValueChanged<Attachment> onUploaded;
  final bool enabled;

  @override
  State<AddAttachmentButton> createState() => _AddAttachmentButtonState();
}

class _AddAttachmentButtonState extends State<AddAttachmentButton> {
  bool _busy = false;

  Future<void> _add() async {
    final transfer = context.read<FileTransfer>();
    final messenger = ScaffoldMessenger.of(context);
    final files = await transfer.picker.pick();
    if (files.isEmpty || !mounted) return;
    setState(() => _busy = true);
    for (final f in files) {
      try {
        widget.onUploaded(await transfer.upload(widget.purpose, f));
      } on AssignmentException catch (e) {
        messenger.showSnackBar(
          SnackBar(content: Text('${f.name}: ${assignmentMessage(e.failure)}')),
        );
      }
    }
    if (mounted) setState(() => _busy = false);
  }

  @override
  Widget build(BuildContext context) => Align(
    alignment: AlignmentDirectional.centerStart,
    child: OutlinedButton.icon(
      onPressed: widget.enabled && !_busy ? _add : null,
      icon: _busy
          ? const SizedBox.square(
              dimension: 16,
              child: CircularProgressIndicator(strokeWidth: 2),
            )
          : const Icon(Icons.attach_file),
      label: Text(_busy ? 'Mengunggah…' : 'Tambah lampiran'),
    ),
  );
}

/// Centered message with a retry button, scrollable on short screens.
class AssignmentErrorView extends StatelessWidget {
  const AssignmentErrorView({
    super.key,
    required this.failure,
    required this.onRetry,
  });

  final AssignmentFailure failure;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) => Center(
    child: SingleChildScrollView(
      padding: const EdgeInsets.all(24),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(assignmentMessage(failure), textAlign: TextAlign.center),
          const SizedBox(height: 12),
          OutlinedButton(onPressed: onRetry, child: const Text('Coba lagi')),
        ],
      ),
    ),
  );
}

/// Bottom action area: above the home indicator, max content width.
class BottomActions extends StatelessWidget {
  const BottomActions({super.key, required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Material(
    elevation: 3,
    child: SafeArea(
      top: false,
      child: Center(
        heightFactor: 1,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 720),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
            child: Wrap(
              alignment: WrapAlignment.end,
              spacing: 12,
              runSpacing: 8,
              children: children,
            ),
          ),
        ),
      ),
    ),
  );
}
