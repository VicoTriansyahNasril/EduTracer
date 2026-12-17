import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../../assignments/presentation/attachment_tile.dart' show BottomActions;
import '../data/guardian_models.dart';
import '../data/guardians_api.dart';

/// "Tautkan anak": the parent enters the invite code from the school.
/// Pops with the linked [Child].
class LinkChildPage extends StatefulWidget {
  const LinkChildPage({super.key});

  @override
  State<LinkChildPage> createState() => _LinkChildPageState();
}

class _LinkChildPageState extends State<LinkChildPage> {
  final _code = TextEditingController();
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _code.dispose();
    super.dispose();
  }

  bool get _complete =>
      _code.text.replaceAll(RegExp('[^A-Za-z0-9]'), '').length == 8;

  Future<void> _submit() async {
    if (!_complete || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final child = await context.read<GuardiansApi>().link(_code.text);
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('${child.name} berhasil ditautkan.')),
      );
      Navigator.of(context).pop(child);
    } on GuardianException catch (e) {
      if (mounted) setState(() => _error = guardianMessage(e.failure));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: const Text('Tautkan Anak')),
      body: ResponsiveBody(
        bottom: false,
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            Icon(
              Icons.family_restroom_outlined,
              size: 48,
              color: theme.colorScheme.primary,
            ),
            const SizedBox(height: 12),
            const Text(
              'Masukkan kode undangan 8 karakter yang Anda terima dari '
              'sekolah, misalnya ABCD-2345. Satu kode hanya untuk satu anak '
              'dan berlaku 7 hari.',
              textAlign: TextAlign.center,
            ),
            const SizedBox(height: 24),
            TextField(
              key: const Key('invite-code'),
              controller: _code,
              autofocus: true,
              enabled: !_busy,
              textCapitalization: TextCapitalization.characters,
              inputFormatters: [
                FilteringTextInputFormatter.allow(RegExp('[A-Za-z0-9- ]')),
                LengthLimitingTextInputFormatter(11),
              ],
              decoration: InputDecoration(
                labelText: 'Kode undangan',
                border: const OutlineInputBorder(),
                errorText: _error,
                errorMaxLines: 4,
              ),
              onChanged: (_) => setState(() => _error = null),
              onSubmitted: (_) => _submit(),
            ),
          ],
        ),
      ),
      bottomNavigationBar: BottomActions(
        children: [
          FilledButton.icon(
            key: const Key('link-child'),
            onPressed: _complete && !_busy ? _submit : null,
            icon: _busy
                ? const SizedBox.square(
                    dimension: 18,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  )
                : const Icon(Icons.link),
            label: const Text('Tautkan'),
          ),
        ],
      ),
    );
  }
}
