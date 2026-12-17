import 'package:edutracer/features/guardians/data/guardian_models.dart';
import 'package:edutracer/features/guardians/data/guardians_api.dart';
import 'package:edutracer/features/guardians/presentation/link_child_page.dart';
import 'package:edutracer/features/guardians/presentation/parent_home.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/layout.dart';

class _MockApi extends Mock implements GuardiansApi {}

/// Safe-area and responsive checks of the link page and the parent home.
void main() {
  late _MockApi api;

  setUp(() => api = _MockApi());

  Future<void> pump(WidgetTester tester, Widget home) async {
    await tester.pumpWidget(
      RepositoryProvider<GuardiansApi>.value(
        value: api,
        child: MaterialApp(home: home),
      ),
    );
    await tester.pumpAndSettle();
  }

  for (final device in devices) {
    testWidgets('link child fits a ${device.name} with the keyboard', (
      tester,
    ) async {
      useDevice(tester, device);
      await pump(tester, const LinkChildPage());
      expectNoOverflow(tester);
      final button = find.byKey(const Key('link-child'));
      expectAboveHomeIndicator(tester, button, device);
      expectInsideSafeArea(tester, button, device);

      final field = find.byKey(const Key('invite-code'));
      withKeyboard(tester, height: device.size.height * 0.4);
      await tester.pumpAndSettle();
      expectNoOverflow(tester);
      await tester.ensureVisible(field);
      await tester.pumpAndSettle();
      expect(
        tester.getRect(field).bottom,
        lessThanOrEqualTo(device.size.height * 0.6),
        reason: 'field above the keyboard',
      );
    });

    testWidgets('parent home fits a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.children()).thenAnswer(
        (_) async => [
          for (var i = 0; i < 4; i++)
            Child(
              id: 'c$i',
              name: 'Anak Nomor $i Dengan Nama Yang Sangat Panjang Sekali',
              relationship: Relationship.guardian,
              className: 'XII IPA $i',
            ),
        ],
      );
      await pump(
        tester,
        Scaffold(
          body: SafeArea(child: ListView(children: const [ParentHome()])),
        ),
      );
      expectNoOverflow(tester);
      final jadwal = find.text('Jadwal pelajaran');
      final kehadiran = find.text('Kehadiran');
      final wide = device.size.width - device.padding.horizontal >= 700;
      if (wide) {
        expect(
          tester.getRect(jadwal).top,
          tester.getRect(kehadiran).top,
          reason: 'two columns',
        );
      }
      final last = find.byKey(const Key('open-link-child'));
      await tester.ensureVisible(last);
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, last, device);
    });
  }
}
