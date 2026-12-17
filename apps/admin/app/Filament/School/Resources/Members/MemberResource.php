<?php

namespace App\Filament\School\Resources\Members;

use App\Filament\School\Resources\Members\Pages\CreateMember;
use App\Filament\School\Resources\Members\Pages\EditMember;
use App\Filament\School\Resources\Members\Pages\ListMembers;
use App\Filament\School\Resources\Members\Schemas\MemberForm;
use App\Filament\School\Resources\Members\Tables\MembersTable;
use App\Models\SchoolMembership;
use BackedEnum;
use Filament\Resources\Resource;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;

/**
 * Members (teachers, students, parents, school admins) of the current tenant
 * school. Filament tenancy scopes every query to School::memberships().
 */
class MemberResource extends Resource
{
    protected static ?string $model = SchoolMembership::class;

    protected static ?string $slug = 'members';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'memberships';

    protected static ?string $modelLabel = 'anggota';

    protected static ?string $pluralModelLabel = 'anggota';

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedUsers;

    public static function form(Schema $schema): Schema
    {
        return MemberForm::configure($schema);
    }

    public static function table(Table $table): Table
    {
        return MembersTable::configure($table);
    }

    public static function getEloquentQuery(): Builder
    {
        return parent::getEloquentQuery()->with('user');
    }

    public static function getPages(): array
    {
        return [
            'index' => ListMembers::route('/'),
            'create' => CreateMember::route('/create'),
            'edit' => EditMember::route('/{record}/edit'),
        ];
    }
}
